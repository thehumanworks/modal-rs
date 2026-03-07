use base64::Engine;
use sha2::{Digest, Sha256};

use crate::api::{self, BlobCreateRequest, BlobGetRequest};
use crate::client::ModalClient;
use crate::error::{Error, Result};

pub(crate) const LARGE_FILE_BLOB_THRESHOLD_BYTES: usize = 4 * 1024 * 1024;

pub(crate) fn sha256_hex(data: &[u8]) -> String {
    let digest = Sha256::digest(data);
    let mut output = String::with_capacity(digest.len() * 2);
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut output, "{byte:02x}");
    }
    output
}

pub(crate) async fn upload_blob(client: &mut ModalClient, data: &[u8]) -> Result<String> {
    let sha256_digest = Sha256::digest(data);
    let sha256_b64 = base64::engine::general_purpose::STANDARD.encode(sha256_digest);

    let response = client
        .inner_mut()
        .blob_create(BlobCreateRequest {
            content_md5: String::new(),
            content_sha256_base64: sha256_b64,
            content_length: data.len() as i64,
        })
        .await?
        .into_inner();

    let blob_id = response.blob_id.clone();

    match response.upload_type_oneof {
        Some(api::blob_create_response::UploadTypeOneof::UploadUrl(url)) => {
            let http = reqwest::Client::new();
            let response = http
                .put(url)
                .header(reqwest::header::CONTENT_TYPE, "application/octet-stream")
                .body(data.to_vec())
                .send()
                .await
                .map_err(|err| Error::Remote(format!("blob upload failed: {}", err)))?;
            if !response.status().is_success() {
                return Err(Error::Remote(format!(
                    "blob upload failed with status {}",
                    response.status()
                )));
            }
        }
        Some(api::blob_create_response::UploadTypeOneof::Multipart(_)) => {
            return Err(Error::Invalid(
                "multipart blob uploads are not yet supported".to_string(),
            ));
        }
        None => {
            return Err(Error::Remote(
                "blob_create response missing upload URL".to_string(),
            ));
        }
    }

    Ok(blob_id)
}

pub(crate) async fn download_blob(client: &mut ModalClient, blob_id: &str) -> Result<Vec<u8>> {
    let response = client
        .inner_mut()
        .blob_get(BlobGetRequest {
            blob_id: blob_id.to_string(),
        })
        .await?
        .into_inner();

    let http = reqwest::Client::new();
    let response = http
        .get(response.download_url)
        .send()
        .await
        .map_err(|err| Error::Remote(format!("blob download failed: {}", err)))?;
    if !response.status().is_success() {
        return Err(Error::Remote(format!(
            "blob download failed with status {}",
            response.status()
        )));
    }

    let body = response
        .bytes()
        .await
        .map_err(|err| Error::Remote(format!("blob download failed: {}", err)))?;
    Ok(body.to_vec())
}

#[cfg(test)]
mod tests {
    use super::sha256_hex;

    #[test]
    fn sha256_hex_encodes_lowercase_digest() {
        assert_eq!(
            sha256_hex(b"hello"),
            "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824"
        );
    }
}
