import modal

image_config = modal.Dict.from_name("agpy-image-config", create_if_missing=True)


def set_image_id(name: str, image_id: str):
    image_config[name] = image_id


def get_image_id(name: str) -> str:
    return image_config.get(name, None)


def set_base_image_id(image_id: str):
    """Set the base image ID."""
    set_image_id("base", image_id)
    return {"image_id": image_id, "name": "base"}


def get_base_image_id() -> str | None:
    """Get the base image ID."""
    return get_image_id("base")


def set_codex_image_id(image_id: str):
    """Set the codex image ID."""
    set_image_id("codex", image_id)
    return {"image_id": image_id, "name": "codex"}


def get_codex_image_id() -> str | None:
    """Get the codex image ID."""
    return get_image_id("codex")


def set_claude_image_id(image_id: str):
    """Set the claude image ID."""
    set_image_id("claude", image_id)
    return {"image_id": image_id, "name": "claude"}


def get_claude_image_id() -> str | None:
    """Get the claude image ID."""
    return get_image_id("claude")


def set_cursor_image_id(image_id: str):
    """Set the cursor image ID."""
    set_image_id("cursor", image_id)
    return {"image_id": image_id, "name": "cursor"}


def get_cursor_image_id() -> str | None:
    """Get the cursor image ID."""
    return get_image_id("cursor")
