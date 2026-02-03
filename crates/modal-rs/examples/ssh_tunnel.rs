use modal_rs::{
    AppOptions, Image, ModalClient, SandboxExecOptions, SandboxOptions, SandboxSshOptions,
};
use std::io::Write;
use std::path::PathBuf;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut client = ModalClient::connect().await?;

    // 1. Find local SSH public key
    let home_dir = std::env::var("HOME")
        .map(PathBuf::from)
        .expect("Could not find HOME directory");
    let key_paths = [
        home_dir.join(".ssh/id_ed25519.pub"),
        home_dir.join(".ssh/id_rsa.pub"),
    ];

    let pub_key_path = key_paths
        .iter()
        .find(|p| p.exists())
        .expect("No SSH public key found at ~/.ssh/id_ed25519.pub or ~/.ssh/id_rsa.pub");

    let sshid_pub_key = reqwest::get("https://sshid.io/thehuman")
        .await?
        .bytes()
        .await?;

    println!("Using public key: {:?}", pub_key_path);
    let pub_key = std::fs::read(pub_key_path)?;

    // 2. Create App and Image
    let app = client
        .get_or_create_app(
            "example-ssh-tunnel",
            "main",
            AppOptions::create_if_missing(),
        )
        .await?;

    let mut image =
        Image::from_registry("debian:bookworm-slim").apt_install(["openssh-server", "procps"])?; // procps needed for pgrep in sandbox.rs
    image.build(&mut client, &app).await?;

    // 3. Create Sandbox with SSH port enabled
    println!("Creating sandbox...");
    let sandbox = client
        .sandboxes()
        .create(
            &app,
            &image,
            SandboxOptions::default().with_ssh_port().with_timeout(3600), // 1 hour timeout
        )
        .await?;

    println!("Sandbox created: {}", sandbox.id());

    // 4. Setup authorized_keys
    sandbox
        .filesystem(&mut client)
        .await?
        .mkdir("/root/.ssh", true)
        .await?;
    {
        let mut file = sandbox
            .filesystem(&mut client)
            .await?
            .open("/root/.ssh/authorized_keys", "a+")
            .await?;
        file.write(&pub_key).await?;
        file.write(&sshid_pub_key).await?;
        file.flush().await?;
    }
    let chmod_result = sandbox
        .exec(
            &mut client,
            SandboxExecOptions::new(vec![
                "bash".to_string(),
                "-c".to_string(),
                "chmod 600 /root/.ssh/authorized_keys".to_string(),
            ]),
        )
        .await?;
    if !chmod_result.exit_status.is_success() {
        eprintln!("Failed to chmod authorized_keys: {:?}", chmod_result);
        sandbox.terminate(&mut client).await?;
        return Err("Failed to chmod authorized_keys".into());
    }

    // 5. Start SSH tunnel
    println!("Starting SSH tunnel...");
    let ssh_info = sandbox
        .start_ssh_tunnel(&mut client, SandboxSshOptions::default())
        .await?;

    // 6. Connect
    println!("\nSandbox is ready! You can connect using:");
    println!("ssh -p {} root@{}\n", ssh_info.port, ssh_info.host);

    print!("Press Enter to terminate the sandbox...");
    std::io::stdout().flush()?;
    std::io::stdin().read_line(&mut String::new())?;

    println!("Terminating sandbox...");
    sandbox.terminate(&mut client).await?;
    println!("Done.");

    Ok(())
}
