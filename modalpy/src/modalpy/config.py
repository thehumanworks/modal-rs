import modal

image_config = modal.Dict.from_name("image-config", create_if_missing=True)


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


def set_claude_code_image_id(image_id: str):
    """Set the claude_code image ID."""
    set_image_id("claude_code", image_id)
    return {"image_id": image_id, "name": "claude_code"}


def get_claude_code_image_id() -> str | None:
    """Get the claude_code image ID."""
    return get_image_id("claude_code")


def set_gemini_image_id(image_id: str):
    """Set the gemini image ID."""
    set_image_id("gemini", image_id)
    return {"image_id": image_id, "name": "gemini"}


def get_gemini_image_id() -> str | None:
    """Get the gemini image ID."""
    return get_image_id("gemini")


def set_opencode_image_id(image_id: str):
    """Set the opencode image ID."""
    set_image_id("opencode", image_id)
    return {"image_id": image_id, "name": "opencode"}


def get_opencode_image_id() -> str | None:
    """Get the opencode image ID."""
    return get_image_id("opencode")


def set_cursor_agent_image_id(image_id: str):
    """Set the cursor_agent image ID."""
    set_image_id("cursor_agent", image_id)
    return {"image_id": image_id, "name": "cursor_agent"}


def get_cursor_agent_image_id() -> str | None:
    """Get the cursor_agent image ID."""
    return get_image_id("cursor_agent")
