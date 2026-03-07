//! Modal Queue abstraction.

use std::collections::VecDeque;
use std::future::Future;
use std::marker::PhantomData;
use std::pin::Pin;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::task::{Context, Poll};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use futures_util::Stream;
use futures_util::future::{BoxFuture, FutureExt};
use serde::{Serialize, de::DeserializeOwned};
use tokio::sync::{Mutex, watch};
use tokio::time::MissedTickBehavior;

use crate::api::{
    ListPagination, ObjectCreationType, QueueClearRequest, QueueDeleteRequest,
    QueueGetOrCreateRequest, QueueGetRequest, QueueHeartbeatRequest, QueueLenRequest,
    QueueListRequest, QueueMetadata, QueueNextItemsRequest, QueueNextItemsResponse,
    QueuePutRequest,
};
use crate::client::ModalClient;
use crate::error::{Error, Result};
use crate::pickle;

const DEFAULT_PARTITION_TTL_SECONDS: i32 = 24 * 60 * 60;
const EPHEMERAL_QUEUE_HEARTBEAT_INTERVAL: Duration = Duration::from_secs(30);
const EPHEMERAL_QUEUE_HEARTBEAT_ERROR_BACKOFF: Duration = Duration::from_secs(5);
const MAX_QUEUE_GET_POLL_TIMEOUT: Duration = Duration::from_secs(50);
const MAX_QUEUE_ITERATE_POLL_TIMEOUT: Duration = Duration::from_secs(30);
const INITIAL_QUEUE_PUT_BACKOFF: Duration = Duration::from_millis(100);
const MAX_QUEUE_PUT_BACKOFF: Duration = Duration::from_secs(30);

#[derive(Debug)]
struct EphemeralQueueState {
    stop_tx: watch::Sender<bool>,
    join_handle: Mutex<Option<tokio::task::JoinHandle<()>>>,
    closed: AtomicBool,
}

impl EphemeralQueueState {
    async fn stop(&self) {
        let _ = self.stop_tx.send(true);

        let mut handle = self.join_handle.lock().await;
        if let Some(join) = handle.take() {
            let _ = join.await;
        }
    }
}

async fn run_ephemeral_heartbeat_loop<F, Fut>(
    mut stop_rx: watch::Receiver<bool>,
    interval: Duration,
    mut heartbeat: F,
) where
    F: FnMut() -> Fut + Send + 'static,
    Fut: Future<Output = std::result::Result<(), tonic::Status>> + Send + 'static,
{
    let mut ticker = tokio::time::interval(interval);
    ticker.set_missed_tick_behavior(MissedTickBehavior::Delay);

    loop {
        tokio::select! {
            _ = stop_rx.changed() => {
                if *stop_rx.borrow() {
                    break;
                }
            }
            _ = ticker.tick() => {
                match heartbeat().await {
                    Ok(()) => {}
                    Err(status) => {
                        if status.code() == tonic::Code::NotFound {
                            break;
                        }

                        let backoff = tokio::time::sleep(EPHEMERAL_QUEUE_HEARTBEAT_ERROR_BACKOFF);
                        tokio::pin!(backoff);
                        tokio::select! {
                            _ = &mut backoff => {}
                            _ = stop_rx.changed() => {
                                if *stop_rx.borrow() {
                                    break;
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Represents a Modal Queue.
#[derive(Debug, Clone)]
pub struct Queue {
    client: ModalClient,
    id: String,
    name: Option<String>,
    environment: Option<String>,
    ephemeral: Option<Arc<EphemeralQueueState>>,
}

impl Queue {
    pub(crate) fn new(
        client: ModalClient,
        id: impl Into<String>,
        name: Option<String>,
        environment: Option<String>,
    ) -> Self {
        Self {
            client,
            id: id.into(),
            name,
            environment,
            ephemeral: None,
        }
    }

    fn with_ephemeral_state(mut self, state: Arc<EphemeralQueueState>) -> Self {
        self.ephemeral = Some(state);
        self
    }

    /// Get the queue ID.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// Get the queue name, if known.
    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    /// Get the queue environment, if known.
    pub fn environment(&self) -> Option<&str> {
        self.environment.as_deref()
    }

    /// Stop the heartbeat for an ephemeral queue and delete it server-side.
    pub async fn close_ephemeral(&self) -> Result<()> {
        let state = self.ephemeral.as_ref().ok_or_else(|| {
            Error::Invalid("close_ephemeral can only be called on ephemeral queues".to_string())
        })?;

        if state
            .closed
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return Ok(());
        }

        state.stop().await;

        let mut client = self.client.clone();
        let result = match client
            .inner_mut()
            .queue_delete(QueueDeleteRequest {
                queue_id: self.id.clone(),
            })
            .await
        {
            Ok(_) => Ok(()),
            Err(status) if status.code() == tonic::Code::NotFound => Ok(()),
            Err(status) => Err(Error::Status(status)),
        };

        if result.is_err() {
            state.closed.store(false, Ordering::SeqCst);
        }

        result
    }

    /// Clear one partition or all partitions in the queue.
    pub async fn clear(&mut self, options: QueueClearOptions) -> Result<()> {
        self.client
            .inner_mut()
            .queue_clear(queue_clear_request(&self.id, options)?)
            .await?;
        Ok(())
    }

    /// Remove and decode the next value in the queue.
    pub async fn get<T: DeserializeOwned>(
        &mut self,
        options: QueueGetOptions,
    ) -> Result<Option<T>> {
        let values = self.get_raw_many(1, options).await?;
        values
            .into_iter()
            .next()
            .map(|value| pickle::decode(&value))
            .transpose()
    }

    /// Remove and decode up to `n_values` items from the queue.
    pub async fn get_many<T: DeserializeOwned>(
        &mut self,
        n_values: i32,
        options: QueueGetOptions,
    ) -> Result<Vec<T>> {
        let values = self.get_raw_many(n_values, options).await?;
        values
            .into_iter()
            .map(|value| pickle::decode(&value))
            .collect()
    }

    /// Remove one raw value from the queue.
    pub async fn get_raw(&mut self, options: QueueGetOptions) -> Result<Option<Vec<u8>>> {
        Ok(self.get_raw_many(1, options).await?.into_iter().next())
    }

    /// Remove up to `n_values` raw items from the queue.
    pub async fn get_raw_many(
        &mut self,
        n_values: i32,
        options: QueueGetOptions,
    ) -> Result<Vec<Vec<u8>>> {
        if n_values <= 0 {
            return Err(Error::Invalid("n_values must be positive".to_string()));
        }

        let partition_key = validate_partition_key(options.partition.as_deref())?;
        if !options.block {
            let response = self
                .client
                .inner_mut()
                .queue_get(QueueGetRequest {
                    queue_id: self.id.clone(),
                    timeout: 0.0,
                    n_values,
                    partition_key,
                })
                .await?
                .into_inner();
            return Ok(response.values);
        }

        let started_at = Instant::now();
        let mut poll_timeout = options.timeout.unwrap_or(MAX_QUEUE_GET_POLL_TIMEOUT);
        if poll_timeout > MAX_QUEUE_GET_POLL_TIMEOUT {
            poll_timeout = MAX_QUEUE_GET_POLL_TIMEOUT;
        }

        loop {
            let response = self
                .client
                .inner_mut()
                .queue_get(QueueGetRequest {
                    queue_id: self.id.clone(),
                    timeout: poll_timeout.as_secs_f32(),
                    n_values,
                    partition_key: partition_key.clone(),
                })
                .await?
                .into_inner();

            if !response.values.is_empty() {
                return Ok(response.values);
            }

            if let Some(timeout) = options.timeout {
                let elapsed = started_at.elapsed();
                if elapsed >= timeout {
                    return Ok(Vec::new());
                }

                let remaining = timeout.saturating_sub(elapsed);
                poll_timeout = remaining.min(MAX_QUEUE_GET_POLL_TIMEOUT);
            }
        }
    }

    /// Encode and add one value to the queue.
    pub async fn put<V: Serialize>(&mut self, value: &V, options: QueuePutOptions) -> Result<()> {
        self.put_many(std::iter::once(value), options).await
    }

    /// Encode and add multiple values to the queue.
    pub async fn put_many<'a, V, I>(&mut self, values: I, options: QueuePutOptions) -> Result<()>
    where
        V: Serialize + 'a,
        I: IntoIterator<Item = &'a V>,
    {
        let encoded_values: Result<Vec<Vec<u8>>> = values.into_iter().map(pickle::encode).collect();
        self.put_raw_many(encoded_values?, options).await
    }

    /// Add one raw value to the queue.
    pub async fn put_raw(&mut self, value: Vec<u8>, options: QueuePutOptions) -> Result<()> {
        self.put_raw_many(std::iter::once(value), options).await
    }

    /// Add multiple raw values to the queue.
    pub async fn put_raw_many<I>(&mut self, values: I, options: QueuePutOptions) -> Result<()>
    where
        I: IntoIterator<Item = Vec<u8>>,
    {
        let values: Vec<Vec<u8>> = values.into_iter().collect();
        if values.is_empty() {
            return Err(Error::Invalid(
                "queue put requires at least one value".to_string(),
            ));
        }

        let request = queue_put_request(&self.id, values, &options)?;
        if !options.block {
            self.client.inner_mut().queue_put(request).await?;
            return Ok(());
        }

        let started_at = Instant::now();
        let mut backoff = INITIAL_QUEUE_PUT_BACKOFF;

        loop {
            match self.client.inner_mut().queue_put(request.clone()).await {
                Ok(_) => return Ok(()),
                Err(status) if status.code() == tonic::Code::ResourceExhausted => {
                    if let Some(timeout) = options.timeout
                        && started_at.elapsed() >= timeout
                    {
                        return Err(Error::Status(status));
                    }
                    tokio::time::sleep(backoff).await;
                    backoff = (backoff * 2).min(MAX_QUEUE_PUT_BACKOFF);
                }
                Err(status) => return Err(Error::Status(status)),
            }
        }
    }

    /// Return the number of values in the selected queue partition.
    pub async fn len(&mut self, options: QueueLenOptions) -> Result<u64> {
        let response = self
            .client
            .inner_mut()
            .queue_len(queue_len_request(&self.id, options)?)
            .await?
            .into_inner();
        Ok(response.len as u64)
    }

    /// Iterate through queue items without mutating the queue.
    pub fn iterate<T: DeserializeOwned>(
        &self,
        options: QueueIterateOptions,
    ) -> Result<QueueIter<T>> {
        QueueIter::new(self.client.clone(), self.id.clone(), options)
    }
}

/// Options for referencing a named queue.
#[derive(Debug, Clone, Default)]
pub struct QueueFromNameOptions {
    /// If true, create the queue if it does not already exist.
    pub create_if_missing: bool,
}

impl QueueFromNameOptions {
    /// Create options with `create_if_missing` set to true.
    pub fn create_if_missing() -> Self {
        Self {
            create_if_missing: true,
        }
    }
}

/// Options for creating a named queue.
#[derive(Debug, Clone, Default)]
pub struct QueueCreateOptions {
    /// If true, succeed when the queue already exists.
    pub allow_existing: bool,
}

impl QueueCreateOptions {
    /// Allow create to succeed when the queue already exists.
    pub fn allow_existing() -> Self {
        Self {
            allow_existing: true,
        }
    }
}

/// Options for deleting a named queue.
#[derive(Debug, Clone, Default)]
pub struct QueueDeleteOptions {
    /// If true, succeed when the queue is missing.
    pub allow_missing: bool,
}

impl QueueDeleteOptions {
    /// Allow delete to succeed when the queue is missing.
    pub fn allow_missing() -> Self {
        Self {
            allow_missing: true,
        }
    }
}

/// Metadata returned when listing queues.
#[derive(Debug, Clone, PartialEq)]
pub struct QueueInfo {
    /// The queue ID.
    pub id: String,
    /// The queue name, when available.
    pub name: Option<String>,
    /// The environment that was listed.
    pub environment: String,
    /// Creation time in Unix seconds, when known.
    pub created_at: Option<f64>,
    /// Queue creator, when known.
    pub created_by: Option<String>,
    /// Number of active partitions reported by the control plane.
    pub num_partitions: i32,
    /// Approximate total number of queued values across partitions.
    pub total_size: i32,
}

impl QueueInfo {
    /// Convert this list entry into a queue handle.
    pub fn queue(&self, client: ModalClient) -> Queue {
        Queue::new(
            client,
            self.id.clone(),
            self.name.clone(),
            Some(self.environment.clone()),
        )
    }
}

/// Options for listing queues.
#[derive(Debug, Clone, Default)]
pub struct QueueListOptions {
    /// Optional maximum number of queues to return.
    pub max_objects: Option<i32>,
    /// Optional upper bound for creation time (Unix timestamp seconds).
    pub created_before: Option<f64>,
    /// Optional cap for partition counting work on the server.
    pub total_size_limit: Option<i32>,
}

impl QueueListOptions {
    /// Limit the number of queues returned.
    pub fn with_max_objects(mut self, max_objects: i32) -> Self {
        self.max_objects = Some(max_objects);
        self
    }

    /// Filter queues created before the given Unix timestamp.
    pub fn with_created_before(mut self, created_before: f64) -> Self {
        self.created_before = Some(created_before);
        self
    }

    /// Limit server-side partition counting work.
    pub fn with_total_size_limit(mut self, total_size_limit: i32) -> Self {
        self.total_size_limit = Some(total_size_limit);
        self
    }
}

/// Options for clearing queue partitions.
#[derive(Debug, Clone, Default)]
pub struct QueueClearOptions {
    /// Target a specific partition.
    pub partition: Option<String>,
    /// Clear all partitions instead of one partition.
    pub all_partitions: bool,
}

impl QueueClearOptions {
    /// Clear all partitions.
    pub fn all_partitions() -> Self {
        Self {
            partition: None,
            all_partitions: true,
        }
    }

    /// Target a specific partition.
    pub fn with_partition(mut self, partition: impl Into<String>) -> Self {
        self.partition = Some(partition.into());
        self
    }
}

/// Options for dequeuing queue values.
#[derive(Debug, Clone, Default)]
pub struct QueueGetOptions {
    /// If true, wait until at least one value is available or timeout expires.
    pub block: bool,
    /// Maximum time to wait when blocking.
    pub timeout: Option<Duration>,
    /// Optional partition key.
    pub partition: Option<String>,
}

impl QueueGetOptions {
    /// Block until at least one item is available.
    pub fn blocking() -> Self {
        Self {
            block: true,
            timeout: None,
            partition: None,
        }
    }

    /// Return immediately when the queue is empty.
    pub fn non_blocking() -> Self {
        Self {
            block: false,
            timeout: None,
            partition: None,
        }
    }

    /// Set a blocking timeout.
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = Some(timeout);
        self
    }

    /// Target a specific partition.
    pub fn with_partition(mut self, partition: impl Into<String>) -> Self {
        self.partition = Some(partition.into());
        self
    }
}

/// Options for enqueuing queue values.
#[derive(Debug, Clone)]
pub struct QueuePutOptions {
    /// If true, retry when the queue is full until timeout expires.
    pub block: bool,
    /// Maximum retry window when blocking.
    pub timeout: Option<Duration>,
    /// Optional partition key.
    pub partition: Option<String>,
    /// Partition idle expiry in seconds.
    pub partition_ttl_seconds: i32,
}

impl Default for QueuePutOptions {
    fn default() -> Self {
        Self {
            block: true,
            timeout: None,
            partition: None,
            partition_ttl_seconds: DEFAULT_PARTITION_TTL_SECONDS,
        }
    }
}

impl QueuePutOptions {
    /// Return an error immediately when the queue is full.
    pub fn non_blocking() -> Self {
        Self {
            block: false,
            ..Self::default()
        }
    }

    /// Set a blocking timeout.
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = Some(timeout);
        self
    }

    /// Target a specific partition.
    pub fn with_partition(mut self, partition: impl Into<String>) -> Self {
        self.partition = Some(partition.into());
        self
    }

    /// Override the partition TTL in seconds.
    pub fn with_partition_ttl_seconds(mut self, partition_ttl_seconds: i32) -> Self {
        self.partition_ttl_seconds = partition_ttl_seconds;
        self
    }
}

/// Options for measuring queue length.
#[derive(Debug, Clone, Default)]
pub struct QueueLenOptions {
    /// Optional partition key.
    pub partition: Option<String>,
    /// If true, return total length across all partitions.
    pub total: bool,
}

impl QueueLenOptions {
    /// Measure total length across all partitions.
    pub fn total() -> Self {
        Self {
            partition: None,
            total: true,
        }
    }

    /// Target a specific partition.
    pub fn with_partition(mut self, partition: impl Into<String>) -> Self {
        self.partition = Some(partition.into());
        self
    }
}

/// Options for queue iteration without mutation.
#[derive(Debug, Clone)]
pub struct QueueIterateOptions {
    /// Optional partition key.
    pub partition: Option<String>,
    /// Maximum time to wait for a new item before ending the stream.
    pub item_poll_timeout: Duration,
}

impl Default for QueueIterateOptions {
    fn default() -> Self {
        Self {
            partition: None,
            item_poll_timeout: MAX_QUEUE_ITERATE_POLL_TIMEOUT,
        }
    }
}

impl QueueIterateOptions {
    /// Target a specific partition.
    pub fn with_partition(mut self, partition: impl Into<String>) -> Self {
        self.partition = Some(partition.into());
        self
    }

    /// Set the per-iteration polling timeout.
    pub fn with_item_poll_timeout(mut self, item_poll_timeout: Duration) -> Self {
        self.item_poll_timeout = item_poll_timeout;
        self
    }
}

/// Namespaced queue operations for `ModalClient`.
pub struct QueueService<'a> {
    client: &'a mut ModalClient,
}

impl<'a> QueueService<'a> {
    pub(crate) fn new(client: &'a mut ModalClient) -> Self {
        Self { client }
    }

    /// Reference a queue by name.
    pub async fn from_name(
        &mut self,
        name: &str,
        environment: &str,
        options: QueueFromNameOptions,
    ) -> Result<Queue> {
        let creation_type = if options.create_if_missing {
            ObjectCreationType::CreateIfMissing
        } else {
            ObjectCreationType::Unspecified
        };

        let response = self
            .client
            .inner_mut()
            .queue_get_or_create(QueueGetOrCreateRequest {
                deployment_name: name.to_string(),
                environment_name: environment.to_string(),
                object_creation_type: creation_type as i32,
            })
            .await?
            .into_inner();

        Ok(Queue::new(
            self.client.clone(),
            response.queue_id,
            queue_name_from_metadata(response.metadata.as_ref()).or_else(|| Some(name.to_string())),
            Some(environment.to_string()),
        ))
    }

    /// Create a named queue.
    pub async fn create(
        &mut self,
        name: &str,
        environment: &str,
        options: QueueCreateOptions,
    ) -> Result<Queue> {
        let creation_type = if options.allow_existing {
            ObjectCreationType::CreateIfMissing
        } else {
            ObjectCreationType::CreateFailIfExists
        };

        let response = self
            .client
            .inner_mut()
            .queue_get_or_create(QueueGetOrCreateRequest {
                deployment_name: name.to_string(),
                environment_name: environment.to_string(),
                object_creation_type: creation_type as i32,
            })
            .await?
            .into_inner();

        Ok(Queue::new(
            self.client.clone(),
            response.queue_id,
            queue_name_from_metadata(response.metadata.as_ref()).or_else(|| Some(name.to_string())),
            Some(environment.to_string()),
        ))
    }

    /// Create a new ephemeral queue.
    pub async fn ephemeral(&mut self, environment: &str) -> Result<Queue> {
        let response = self
            .client
            .inner_mut()
            .queue_get_or_create(QueueGetOrCreateRequest {
                deployment_name: String::new(),
                environment_name: environment.to_string(),
                object_creation_type: ObjectCreationType::Ephemeral as i32,
            })
            .await?
            .into_inner();

        let queue_id = response.queue_id.clone();
        let heartbeat_client = self.client.inner_mut().clone();
        let (stop_tx, stop_rx) = watch::channel(false);

        let join_handle = tokio::spawn(async move {
            run_ephemeral_heartbeat_loop(stop_rx, EPHEMERAL_QUEUE_HEARTBEAT_INTERVAL, move || {
                let queue_id = queue_id.clone();
                let mut client = heartbeat_client.clone();
                async move {
                    client
                        .queue_heartbeat(QueueHeartbeatRequest { queue_id })
                        .await
                        .map(|_| ())
                }
            })
            .await;
        });

        let state = Arc::new(EphemeralQueueState {
            stop_tx,
            join_handle: Mutex::new(Some(join_handle)),
            closed: AtomicBool::new(false),
        });

        Ok(Queue::new(
            self.client.clone(),
            response.queue_id,
            None,
            Some(environment.to_string()),
        )
        .with_ephemeral_state(state))
    }

    /// Delete a named queue.
    pub async fn delete(
        &mut self,
        name: &str,
        environment: &str,
        options: QueueDeleteOptions,
    ) -> Result<()> {
        let queue = match self
            .from_name(name, environment, QueueFromNameOptions::default())
            .await
        {
            Ok(queue) => queue,
            Err(err) => {
                if options.allow_missing
                    && let Error::Status(status) = &err
                    && status.code() == tonic::Code::NotFound
                {
                    return Ok(());
                }
                return Err(err);
            }
        };

        self.client
            .inner_mut()
            .queue_delete(QueueDeleteRequest {
                queue_id: queue.id().to_string(),
            })
            .await?;

        Ok(())
    }

    /// List queues in the given environment.
    pub async fn list(
        &mut self,
        environment: &str,
        options: QueueListOptions,
    ) -> Result<Vec<QueueInfo>> {
        if let Some(max_objects) = options.max_objects
            && max_objects < 0
        {
            return Err(Error::Invalid("max_objects cannot be negative".to_string()));
        }
        if let Some(total_size_limit) = options.total_size_limit
            && total_size_limit < 0
        {
            return Err(Error::Invalid(
                "total_size_limit cannot be negative".to_string(),
            ));
        }

        let mut queues = Vec::new();
        let mut created_before = options
            .created_before
            .unwrap_or_else(current_timestamp_secs);

        loop {
            let remaining = options
                .max_objects
                .map(|max| max.saturating_sub(queues.len() as i32));
            let max_page_size = match remaining {
                Some(0) => break,
                Some(remaining) => remaining.clamp(1, 100),
                None => 100,
            };

            let response = self
                .client
                .inner_mut()
                .queue_list(QueueListRequest {
                    environment_name: environment.to_string(),
                    total_size_limit: options.total_size_limit.unwrap_or_default(),
                    pagination: Some(ListPagination {
                        max_objects: max_page_size,
                        created_before,
                    }),
                })
                .await?
                .into_inner();

            if response.queues.is_empty() {
                break;
            }

            for item in response.queues.iter() {
                queues.push(queue_info_from_item(item, environment));
            }

            let last_created_at = response.queues.last().and_then(queue_created_at);
            if response.queues.len() < max_page_size as usize {
                break;
            }

            match last_created_at {
                Some(timestamp) => created_before = timestamp,
                None => break,
            }
        }

        if let Some(max_objects) = options.max_objects {
            queues.truncate(max_objects as usize);
        }

        Ok(queues)
    }
}

/// Stream of decoded queue items returned by `Queue::iterate`.
pub struct QueueIter<T> {
    client: ModalClient,
    queue_id: String,
    partition_key: Vec<u8>,
    item_poll_timeout: Duration,
    fetch_deadline: Instant,
    last_entry_id: Option<String>,
    buffer: VecDeque<Vec<u8>>,
    pending: Option<BoxFuture<'static, Result<QueueNextItemsResponse>>>,
    finished: bool,
    _marker: PhantomData<T>,
}

impl<T> Unpin for QueueIter<T> {}

impl<T> QueueIter<T>
where
    T: DeserializeOwned,
{
    fn new(client: ModalClient, queue_id: String, options: QueueIterateOptions) -> Result<Self> {
        Ok(Self {
            client,
            queue_id,
            partition_key: validate_partition_key(options.partition.as_deref())?,
            item_poll_timeout: options.item_poll_timeout,
            fetch_deadline: Instant::now() + options.item_poll_timeout,
            last_entry_id: None,
            buffer: VecDeque::new(),
            pending: None,
            finished: false,
            _marker: PhantomData,
        })
    }
}

impl<T> Stream for QueueIter<T>
where
    T: DeserializeOwned,
{
    type Item = Result<T>;

    fn poll_next(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        let this = self.get_mut();

        loop {
            if let Some(value) = this.buffer.pop_front() {
                return Poll::Ready(Some(pickle::decode(&value)));
            }

            if this.finished {
                return Poll::Ready(None);
            }

            if this.pending.is_none() {
                let poll_duration = this
                    .fetch_deadline
                    .saturating_duration_since(Instant::now())
                    .min(MAX_QUEUE_ITERATE_POLL_TIMEOUT);

                let request = QueueNextItemsRequest {
                    queue_id: this.queue_id.clone(),
                    partition_key: this.partition_key.clone(),
                    last_entry_id: this.last_entry_id.clone().unwrap_or_default(),
                    item_poll_timeout: poll_duration.as_secs_f32(),
                };

                let mut client = this.client.clone();
                this.pending = Some(
                    async move {
                        client
                            .inner_mut()
                            .queue_next_items(request)
                            .await
                            .map(|response| response.into_inner())
                            .map_err(Error::from)
                    }
                    .boxed(),
                );
            }

            match this
                .pending
                .as_mut()
                .expect("pending future")
                .poll_unpin(cx)
            {
                Poll::Pending => return Poll::Pending,
                Poll::Ready(Err(err)) => {
                    this.pending = None;
                    this.finished = true;
                    return Poll::Ready(Some(Err(err)));
                }
                Poll::Ready(Ok(response)) => {
                    this.pending = None;

                    if response.items.is_empty() {
                        if Instant::now() > this.fetch_deadline {
                            this.finished = true;
                            return Poll::Ready(None);
                        }
                        continue;
                    }

                    for item in response.items {
                        this.last_entry_id = Some(item.entry_id);
                        this.buffer.push_back(item.value);
                    }
                    this.fetch_deadline = Instant::now() + this.item_poll_timeout;
                }
            }
        }
    }
}

fn queue_name_from_metadata(metadata: Option<&QueueMetadata>) -> Option<String> {
    metadata
        .map(|metadata| metadata.name.as_str())
        .filter(|name| !name.is_empty())
        .map(|name| name.to_string())
}

fn queue_created_at(item: &crate::api::queue_list_response::QueueInfo) -> Option<f64> {
    let created_at = item
        .metadata
        .as_ref()
        .and_then(|meta| meta.creation_info.as_ref())
        .map(|info| info.created_at)
        .filter(|value| *value > 0.0);

    let fallback = if item.created_at > 0.0 {
        Some(item.created_at)
    } else {
        None
    };

    created_at.or(fallback)
}

fn queue_info_from_item(
    item: &crate::api::queue_list_response::QueueInfo,
    environment: &str,
) -> QueueInfo {
    let label_name = if item.name.is_empty() {
        None
    } else {
        Some(item.name.clone())
    };

    let created_by = item
        .metadata
        .as_ref()
        .and_then(|meta| meta.creation_info.as_ref())
        .and_then(|info| {
            if info.created_by.is_empty() {
                None
            } else {
                Some(info.created_by.clone())
            }
        });

    QueueInfo {
        id: item.queue_id.clone(),
        name: queue_name_from_metadata(item.metadata.as_ref()).or(label_name),
        environment: environment.to_string(),
        created_at: queue_created_at(item),
        created_by,
        num_partitions: item.num_partitions,
        total_size: item.total_size,
    }
}

fn queue_clear_request(queue_id: &str, options: QueueClearOptions) -> Result<QueueClearRequest> {
    if options.partition.is_some() && options.all_partitions {
        return Err(Error::Invalid(
            "partition must be omitted when clearing all partitions".to_string(),
        ));
    }

    Ok(QueueClearRequest {
        queue_id: queue_id.to_string(),
        partition_key: validate_partition_key(options.partition.as_deref())?,
        all_partitions: options.all_partitions,
    })
}

fn queue_len_request(queue_id: &str, options: QueueLenOptions) -> Result<QueueLenRequest> {
    if options.partition.is_some() && options.total {
        return Err(Error::Invalid(
            "partition must be omitted when requesting total length".to_string(),
        ));
    }

    Ok(QueueLenRequest {
        queue_id: queue_id.to_string(),
        partition_key: validate_partition_key(options.partition.as_deref())?,
        total: options.total,
    })
}

fn queue_put_request(
    queue_id: &str,
    values: Vec<Vec<u8>>,
    options: &QueuePutOptions,
) -> Result<QueuePutRequest> {
    if options.partition_ttl_seconds <= 0 {
        return Err(Error::Invalid(
            "partition_ttl_seconds must be positive".to_string(),
        ));
    }

    Ok(QueuePutRequest {
        queue_id: queue_id.to_string(),
        values,
        partition_key: validate_partition_key(options.partition.as_deref())?,
        partition_ttl_seconds: options.partition_ttl_seconds,
    })
}

fn validate_partition_key(partition: Option<&str>) -> Result<Vec<u8>> {
    let Some(partition) = partition else {
        return Ok(Vec::new());
    };

    let bytes = partition.as_bytes();
    if bytes.is_empty() || bytes.len() > 64 {
        return Err(Error::Invalid(
            "queue partition key must be between 1 and 64 bytes".to_string(),
        ));
    }

    Ok(bytes.to_vec())
}

fn current_timestamp_secs() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs_f64()
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::{
        MAX_QUEUE_ITERATE_POLL_TIMEOUT, QueueClearOptions, QueueGetOptions, QueueInfo,
        QueueIterateOptions, QueueLenOptions, QueueListOptions, QueuePutOptions,
        queue_clear_request, queue_info_from_item, queue_len_request, queue_put_request,
        validate_partition_key,
    };
    use crate::api::{CreationInfo, QueueMetadata, queue_list_response};
    use crate::error::Error;

    #[test]
    fn queue_partition_key_defaults_to_default_partition() {
        assert_eq!(validate_partition_key(None).unwrap(), Vec::<u8>::new());
    }

    #[test]
    fn queue_partition_key_rejects_empty_partition() {
        let err = validate_partition_key(Some("")).unwrap_err();
        match err {
            Error::Invalid(message) => assert!(message.contains("1 and 64 bytes")),
            other => panic!("expected invalid error, got {other:?}"),
        }
    }

    #[test]
    fn queue_clear_request_rejects_partition_and_all_partitions() {
        let err = queue_clear_request(
            "qu-123",
            QueueClearOptions::all_partitions().with_partition("tenant-a"),
        )
        .unwrap_err();
        match err {
            Error::Invalid(message) => assert!(message.contains("clearing all partitions")),
            other => panic!("expected invalid error, got {other:?}"),
        }
    }

    #[test]
    fn queue_len_request_rejects_partition_and_total() {
        let err = queue_len_request(
            "qu-123",
            QueueLenOptions::total().with_partition("tenant-a"),
        )
        .unwrap_err();
        match err {
            Error::Invalid(message) => assert!(message.contains("total length")),
            other => panic!("expected invalid error, got {other:?}"),
        }
    }

    #[test]
    fn queue_put_request_maps_partition_and_ttl() {
        let request = queue_put_request(
            "qu-123",
            vec![crate::pickle::encode(&"hello").unwrap()],
            &QueuePutOptions::default()
                .with_partition("tenant-a")
                .with_partition_ttl_seconds(30),
        )
        .unwrap();

        assert_eq!(request.queue_id, "qu-123");
        assert_eq!(request.partition_key, b"tenant-a");
        assert_eq!(request.partition_ttl_seconds, 30);
        assert_eq!(request.values.len(), 1);
    }

    #[test]
    fn queue_value_round_trip_uses_pickle_encoding() {
        let encoded = crate::pickle::encode(&vec!["alpha", "beta"]).unwrap();
        let decoded: Vec<String> = crate::pickle::decode(&encoded).unwrap();
        assert_eq!(decoded, vec!["alpha".to_string(), "beta".to_string()]);
    }

    #[test]
    fn queue_info_prefers_metadata_name() {
        let item = queue_list_response::QueueInfo {
            name: "fallback".to_string(),
            queue_id: "qu-1".to_string(),
            metadata: Some(QueueMetadata {
                name: "primary".to_string(),
                creation_info: None,
            }),
            ..Default::default()
        };

        let info = queue_info_from_item(&item, "main");
        assert_eq!(
            info,
            QueueInfo {
                id: "qu-1".to_string(),
                name: Some("primary".to_string()),
                environment: "main".to_string(),
                created_at: None,
                created_by: None,
                num_partitions: 0,
                total_size: 0,
            }
        );
    }

    #[test]
    fn queue_info_uses_creation_info_when_present() {
        let item = queue_list_response::QueueInfo {
            name: "queue".to_string(),
            queue_id: "qu-1".to_string(),
            created_at: 1.0,
            num_partitions: 2,
            total_size: 3,
            metadata: Some(QueueMetadata {
                name: "queue".to_string(),
                creation_info: Some(CreationInfo {
                    created_at: 42.0,
                    created_by: "tester".to_string(),
                }),
            }),
        };

        let info = queue_info_from_item(&item, "main");
        assert_eq!(info.created_at, Some(42.0));
        assert_eq!(info.created_by.as_deref(), Some("tester"));
        assert_eq!(info.num_partitions, 2);
        assert_eq!(info.total_size, 3);
    }

    #[test]
    fn queue_list_and_iterate_option_builders_set_values() {
        let list_options = QueueListOptions::default()
            .with_max_objects(5)
            .with_created_before(12.0)
            .with_total_size_limit(7);
        assert_eq!(list_options.max_objects, Some(5));
        assert_eq!(list_options.created_before, Some(12.0));
        assert_eq!(list_options.total_size_limit, Some(7));

        let iterate_options = QueueIterateOptions::default()
            .with_partition("tenant-a")
            .with_item_poll_timeout(Duration::from_secs(2));
        assert_eq!(iterate_options.partition.as_deref(), Some("tenant-a"));
        assert_eq!(iterate_options.item_poll_timeout, Duration::from_secs(2));
    }

    #[test]
    fn queue_iterate_options_default_poll_timeout_is_nonzero() {
        assert_eq!(
            QueueIterateOptions::default().item_poll_timeout,
            MAX_QUEUE_ITERATE_POLL_TIMEOUT
        );
    }

    #[test]
    fn queue_get_option_builders_set_values() {
        let blocking = QueueGetOptions::blocking()
            .with_partition("tenant-a")
            .with_timeout(Duration::from_secs(3));
        assert!(blocking.block);
        assert_eq!(blocking.partition.as_deref(), Some("tenant-a"));
        assert_eq!(blocking.timeout, Some(Duration::from_secs(3)));

        let non_blocking = QueueGetOptions::non_blocking();
        assert!(!non_blocking.block);
    }
}
