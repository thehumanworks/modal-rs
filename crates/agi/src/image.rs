use modal_rs::{DictFromNameOptions, Image, ModalClient};
use std::collections::HashMap;

const IMAGE_CONFIG_DICT: &str = "agi-config";

pub struct ImageService<'m> {
    client: &'m mut ModalClient,
}

impl<'m> ImageService<'m> {
    pub fn new(client: &'m mut ModalClient) -> Self {
        Self { client }
    }

    pub async fn get_image(&mut self, image_id: &str) -> anyhow::Result<Image> {
        let image = self.client.images().from_id(image_id).await?;
        Ok(image)
    }

    pub async fn get_image_from_config(&mut self, alias: &str) -> anyhow::Result<Image> {
        let mut config = self
            .client
            .dicts()
            .from_name(IMAGE_CONFIG_DICT, "main", DictFromNameOptions::default())
            .await?;
        let image_map = config
            .get::<HashMap<String, serde_json::Value>>(alias)
            .await?
            .ok_or_else(|| anyhow::anyhow!("Image alias not found"))?;
        let image_id = image_map
            .get("id")
            .ok_or_else(|| anyhow::anyhow!("Image ID not found"))?
            .as_str()
            .ok_or_else(|| anyhow::anyhow!("Image ID is not a string"))?;
        let image = self.client.images().from_id(image_id).await?;
        Ok(image)
    }
}
