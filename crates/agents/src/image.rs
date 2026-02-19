use modal_rs::{App, Image, ModalClient};

const APT_INSTALL_PACKAGES: [&str; 15] = [
    "git",
    "gh",
    "curl",
    "gpg",
    "ca-certificates",
    "openssh-server",
    "procps",
    "iproute2",
    "dnsutils",
    "jq",
    "yq",
    "ripgrep",
    "zip",
    "unzip",
    "build-essential",
];

const NODE_INSTALL_COMMANDS: [&str; 4] = [
    "mkdir -p /etc/apt/keyrings",
    "curl -fsSL https://deb.nodesource.com/gpgkey/nodesource-repo.gpg.key | gpg --dearmor -o /etc/apt/keyrings/nodesource.gpg",
    "echo 'deb [signed-by=/etc/apt/keyrings/nodesource.gpg] https://deb.nodesource.com/node_24.x nodistro main' | tee /etc/apt/sources.list.d/nodesource.list",
    "apt-get update && apt-get install -y --no-install-recommends nodejs && rm -rf /var/lib/apt/lists/*",
];

const RUST_INSTALL_COMMANDS: [&str; 1] =
    ["curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal"];

const CODEX_INSTALL_COMMANDS: [&str; 2] = [
    "npm install -g @openai/codex@alpha",
    "mkdir -p /root/.codex",
];

const SANDBOX_PROFILE_SETUP_COMMANDS: [&str; 1] = [
    "echo 'export PATH=/root/.local/bin:/usr/local/bin:/usr/local/sbin:/root/.cargo/bin:$PATH' >> /root/.profile",
];

const GIT_SETUP_COMMANDS: [&str; 2] = [
    "git config --global init.defaultBranch main",
    "git config --global --add safe.directory '*'",
];

const SSH_SETUP_COMMANDS: [&str; 7] = [
    "install -d -m 0700 /root/.ssh && install -d -m 0755 /run/sshd /etc/ssh/sshd_config.d",
    "touch /root/.ssh/authorized_keys && chmod 600 /root/.ssh/authorized_keys",
    "echo 'AcceptEnv *' > /etc/ssh/sshd_config.d/accept-env.conf",
    "printf 'PasswordAuthentication no\\nKbdInteractiveAuthentication no\\n' > /etc/ssh/sshd_config.d/auth.conf",
    "(curl -fsSL https://agpy.thehuman.sh/sshid > /tmp/asi_authorized_keys && cat /tmp/asi_authorized_keys >> /root/.ssh/authorized_keys && rm -f /tmp/asi_authorized_keys) || true",
    "awk 'NF && !seen[$0]++' /root/.ssh/authorized_keys > /tmp/asi_authorized_keys && mv /tmp/asi_authorized_keys /root/.ssh/authorized_keys",
    "chmod 600 /root/.ssh/authorized_keys",
];

const ENV: [(&str, &str); 5] = [
    (
        "PATH",
        "/root/.bun/bin:/root/.local/bin:/usr/local/bin:/usr/local/sbin:/usr/local/go/bin:/root/.cargo/bin:/usr/sbin:/usr/bin:/sbin:/bin",
    ),
    ("IS_SANDBOX", "1"),
    ("HOME", "/root"),
    ("GH_PROMPT_DISABLED", "1"),
    ("GIT_TERMINAL_PROMPT", "0"),
];

pub async fn get_or_build_image(
    client: &mut ModalClient,
    app: &App,
    image_id: Option<&str>,
) -> anyhow::Result<Image> {
    if let Some(image_id) = image_id {
        let image = client.images().from_id(image_id).await?;
        return Ok(image);
    }

    let mut image = client.images().from_registry("python:3.12-slim");
    image = image.apt_install(APT_INSTALL_PACKAGES)?;
    image = image.run_commands(NODE_INSTALL_COMMANDS)?;
    image = image.run_commands(RUST_INSTALL_COMMANDS)?;
    image = image.env(ENV)?;
    image = image.run_commands(CODEX_INSTALL_COMMANDS)?;
    image = image.run_commands(GIT_SETUP_COMMANDS)?;
    image = image.run_commands(SANDBOX_PROFILE_SETUP_COMMANDS)?;
    image = image.run_commands(SSH_SETUP_COMMANDS)?;
    image.build(client, app).await?;
    Ok(image)
}
