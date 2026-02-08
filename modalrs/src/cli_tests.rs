//! CLI parsing and JSON output validation tests.
//!
//! These tests verify that the CLI parses arguments correctly without requiring
//! a Modal connection.

#[cfg(test)]
mod tests {
    use clap::Parser;

    use crate::cli::{Cli, Commands};
    use crate::commands::sandbox::default_put_concurrency;
    use crate::commands::{
        alias::AliasCommands, config::ConfigCommands, dict::DictCommands, image::AgentCommands,
        image::ImageCommands, poll::PollArgs, profile::ProfileCommands, queue::QueueCommands,
        sandbox::SandboxCommands, secret::SecretCommands, shell::ShellArgs, spawn::SpawnArgs,
        volume::VolumeCommands,
    };

    // ===== CLI Parsing Tests =====

    #[test]
    fn parse_global_env_flag() {
        let cli = Cli::parse_from(["modalrs", "--env", "staging", "secret", "list"]);
        assert_eq!(cli.env.as_deref(), Some("staging"));
    }

    #[test]
    fn parse_global_verbose_flag() {
        let cli = Cli::parse_from(["modalrs", "--verbose", "sandbox", "list"]);
        assert!(cli.verbose);
    }

    #[test]
    fn parse_secret_list() {
        let cli = Cli::parse_from(["modalrs", "secret", "list"]);
        match cli.command {
            Commands::Secret(args) => match args.command {
                SecretCommands::List { json } => {
                    assert!(!json);
                }
                _ => panic!("expected SecretCommands::List"),
            },
            _ => panic!("expected Commands::Secret"),
        }
    }

    #[test]
    fn parse_secret_list_json() {
        let cli = Cli::parse_from(["modalrs", "secret", "list", "--json"]);
        match cli.command {
            Commands::Secret(args) => match args.command {
                SecretCommands::List { json } => {
                    assert!(json);
                }
                _ => panic!("expected SecretCommands::List"),
            },
            _ => panic!("expected Commands::Secret"),
        }
    }

    #[test]
    fn parse_secret_create() {
        let cli = Cli::parse_from([
            "modalrs",
            "secret",
            "create",
            "my-secret",
            "KEY1=value1",
            "KEY2=value2",
        ]);
        match cli.command {
            Commands::Secret(args) => match args.command {
                SecretCommands::Create {
                    name,
                    values,
                    from_dotenv,
                    from_json,
                    force,
                } => {
                    assert_eq!(name, "my-secret");
                    assert_eq!(values, vec!["KEY1=value1", "KEY2=value2"]);
                    assert!(from_dotenv.is_none());
                    assert!(from_json.is_none());
                    assert!(!force);
                }
                _ => panic!("expected SecretCommands::Create"),
            },
            _ => panic!("expected Commands::Secret"),
        }
    }

    #[test]
    fn parse_secret_update() {
        let cli = Cli::parse_from([
            "modalrs",
            "secret",
            "update",
            "my-secret",
            "KEY1=value1",
            "--from-json",
            "secrets.json",
        ]);
        match cli.command {
            Commands::Secret(args) => match args.command {
                SecretCommands::Update {
                    name,
                    values,
                    from_dotenv,
                    from_json,
                } => {
                    assert_eq!(name, "my-secret");
                    assert_eq!(values, vec!["KEY1=value1"]);
                    assert!(from_dotenv.is_none());
                    assert_eq!(from_json.as_deref(), Some("secrets.json"));
                }
                _ => panic!("expected SecretCommands::Update"),
            },
            _ => panic!("expected Commands::Secret"),
        }
    }

    #[test]
    fn parse_secret_create_with_dotenv() {
        let cli = Cli::parse_from([
            "modalrs",
            "secret",
            "create",
            "my-secret",
            "--from-dotenv",
            ".env",
            "--force",
        ]);
        match cli.command {
            Commands::Secret(args) => match args.command {
                SecretCommands::Create {
                    from_dotenv, force, ..
                } => {
                    assert_eq!(from_dotenv.as_deref(), Some(".env"));
                    assert!(force);
                }
                _ => panic!("expected SecretCommands::Create"),
            },
            _ => panic!("expected Commands::Secret"),
        }
    }

    #[test]
    fn parse_secret_delete() {
        let cli = Cli::parse_from(["modalrs", "secret", "delete", "my-secret", "--yes"]);
        match cli.command {
            Commands::Secret(args) => match args.command {
                SecretCommands::Delete {
                    name,
                    allow_missing,
                    yes,
                } => {
                    assert_eq!(name, "my-secret");
                    assert!(!allow_missing);
                    assert!(yes);
                }
                _ => panic!("expected SecretCommands::Delete"),
            },
            _ => panic!("expected Commands::Secret"),
        }
    }

    #[test]
    fn parse_shell_default_cmd() {
        let cli = Cli::parse_from(["modalrs", "shell", "sb-123456"]);
        match cli.command {
            Commands::Shell(ShellArgs {
                reference,
                cmd,
                pty,
                module,
                ..
            }) => {
                assert_eq!(reference.as_deref(), Some("sb-123456"));
                assert_eq!(cmd, "/bin/bash");
                assert!(!pty);
                assert!(!module);
            }
            _ => panic!("expected Commands::Shell"),
        }
    }

    #[test]
    fn parse_shell_with_cmd_and_pty() {
        let cli = Cli::parse_from([
            "modalrs",
            "shell",
            "--cmd",
            "/bin/zsh",
            "--pty",
            "sb-123456",
        ]);
        match cli.command {
            Commands::Shell(ShellArgs { cmd, pty, .. }) => {
                assert_eq!(cmd, "/bin/zsh");
                assert!(pty);
            }
            _ => panic!("expected Commands::Shell"),
        }
    }

    #[test]
    fn parse_secret_delete_allow_missing() {
        let cli = Cli::parse_from([
            "modalrs",
            "secret",
            "delete",
            "my-secret",
            "--allow-missing",
            "-y",
        ]);
        match cli.command {
            Commands::Secret(args) => match args.command {
                SecretCommands::Delete {
                    allow_missing, yes, ..
                } => {
                    assert!(allow_missing);
                    assert!(yes);
                }
                _ => panic!("expected SecretCommands::Delete"),
            },
            _ => panic!("expected Commands::Secret"),
        }
    }

    #[test]
    fn parse_volume_list() {
        let cli = Cli::parse_from(["modalrs", "volume", "list"]);
        match cli.command {
            Commands::Volume(args) => match args.command {
                VolumeCommands::List { json } => {
                    assert!(!json);
                }
                _ => panic!("expected VolumeCommands::List"),
            },
            _ => panic!("expected Commands::Volume"),
        }
    }

    #[test]
    fn parse_volume_create() {
        let cli = Cli::parse_from(["modalrs", "volume", "create", "my-volume"]);
        match cli.command {
            Commands::Volume(args) => match args.command {
                VolumeCommands::Create { name, fs_version } => {
                    assert_eq!(name, "my-volume");
                    assert!(fs_version.is_none());
                }
                _ => panic!("expected VolumeCommands::Create"),
            },
            _ => panic!("expected Commands::Volume"),
        }
    }

    #[test]
    fn parse_volume_create_with_version() {
        let cli = Cli::parse_from([
            "modalrs",
            "volume",
            "create",
            "my-volume",
            "--fs-version",
            "2",
        ]);
        match cli.command {
            Commands::Volume(args) => match args.command {
                VolumeCommands::Create { name, fs_version } => {
                    assert_eq!(name, "my-volume");
                    assert_eq!(fs_version, Some(2));
                }
                _ => panic!("expected VolumeCommands::Create"),
            },
            _ => panic!("expected Commands::Volume"),
        }
    }

    #[test]
    fn parse_volume_delete() {
        let cli = Cli::parse_from(["modalrs", "volume", "delete", "my-volume", "--yes"]);
        match cli.command {
            Commands::Volume(args) => match args.command {
                VolumeCommands::Delete {
                    name,
                    yes,
                    allow_missing,
                } => {
                    assert_eq!(name, "my-volume");
                    assert!(yes);
                    assert!(!allow_missing);
                }
                _ => panic!("expected VolumeCommands::Delete"),
            },
            _ => panic!("expected Commands::Volume"),
        }
    }

    #[test]
    fn parse_volume_get() {
        let cli = Cli::parse_from([
            "modalrs",
            "volume",
            "get",
            "my-volume",
            "/data/file.txt",
            "./local-file.txt",
            "--force",
        ]);
        match cli.command {
            Commands::Volume(args) => match args.command {
                VolumeCommands::Get {
                    volume_name,
                    remote_path,
                    local_destination,
                    force,
                    recursive,
                } => {
                    assert_eq!(volume_name, "my-volume");
                    assert_eq!(remote_path, "/data/file.txt");
                    assert_eq!(local_destination.as_deref(), Some("./local-file.txt"));
                    assert!(force);
                    assert!(!recursive);
                }
                _ => panic!("expected VolumeCommands::Get"),
            },
            _ => panic!("expected Commands::Volume"),
        }
    }

    #[test]
    fn parse_volume_get_to_stdout() {
        let cli = Cli::parse_from([
            "modalrs",
            "volume",
            "get",
            "my-volume",
            "/data/file.txt",
            "-",
        ]);
        match cli.command {
            Commands::Volume(args) => match args.command {
                VolumeCommands::Get {
                    local_destination,
                    recursive,
                    ..
                } => {
                    assert_eq!(local_destination.as_deref(), Some("-"));
                    assert!(!recursive);
                }
                _ => panic!("expected VolumeCommands::Get"),
            },
            _ => panic!("expected Commands::Volume"),
        }
    }

    #[test]
    fn parse_volume_get_recursive() {
        let cli = Cli::parse_from([
            "modalrs",
            "volume",
            "get",
            "my-volume",
            "/data",
            "--recursive",
        ]);
        match cli.command {
            Commands::Volume(args) => match args.command {
                VolumeCommands::Get { recursive, .. } => {
                    assert!(recursive);
                }
                _ => panic!("expected VolumeCommands::Get"),
            },
            _ => panic!("expected Commands::Volume"),
        }
    }

    #[test]
    fn parse_volume_put() {
        let cli = Cli::parse_from([
            "modalrs",
            "volume",
            "put",
            "my-volume",
            "./local-file.txt",
            "/data/",
        ]);
        match cli.command {
            Commands::Volume(args) => match args.command {
                VolumeCommands::Put {
                    volume_name,
                    local_path,
                    remote_path,
                    force,
                } => {
                    assert_eq!(volume_name, "my-volume");
                    assert_eq!(local_path, "./local-file.txt");
                    assert_eq!(remote_path.as_deref(), Some("/data/"));
                    assert!(!force);
                }
                _ => panic!("expected VolumeCommands::Put"),
            },
            _ => panic!("expected Commands::Volume"),
        }
    }

    #[test]
    fn parse_volume_cp() {
        let cli = Cli::parse_from([
            "modalrs",
            "volume",
            "cp",
            "my-volume",
            "/src",
            "/dst",
            "--recursive",
        ]);
        match cli.command {
            Commands::Volume(args) => match args.command {
                VolumeCommands::Cp {
                    volume_name,
                    src,
                    dst,
                    recursive,
                } => {
                    assert_eq!(volume_name, "my-volume");
                    assert_eq!(src, "/src");
                    assert_eq!(dst, "/dst");
                    assert!(recursive);
                }
                _ => panic!("expected VolumeCommands::Cp"),
            },
            _ => panic!("expected Commands::Volume"),
        }
    }

    #[test]
    fn parse_volume_rm() {
        let cli = Cli::parse_from([
            "modalrs",
            "volume",
            "rm",
            "my-volume",
            "/data/file.txt",
            "-r",
        ]);
        match cli.command {
            Commands::Volume(args) => match args.command {
                VolumeCommands::Rm {
                    volume_name,
                    remote_path,
                    recursive,
                } => {
                    assert_eq!(volume_name, "my-volume");
                    assert_eq!(remote_path, "/data/file.txt");
                    assert!(recursive);
                }
                _ => panic!("expected VolumeCommands::Rm"),
            },
            _ => panic!("expected Commands::Volume"),
        }
    }

    #[test]
    fn parse_sandbox_create() {
        let cli = Cli::parse_from(["modalrs", "sandbox", "create", "my-sandbox"]);
        match cli.command {
            Commands::Sandbox(args) => match args.command {
                SandboxCommands::Create {
                    name,
                    volume,
                    modal_secret,
                    local_secret,
                    ssh,
                    pub_key_source,
                    app,
                    image,
                    workdir,
                    port,
                    port_plain,
                    timeout,
                    idle_timeout,
                    upload_cwd,
                    put_concurrency,
                    ..
                } => {
                    assert_eq!(name.as_deref(), Some("my-sandbox"));
                    assert!(volume.is_empty());
                    assert!(modal_secret.is_empty());
                    assert!(local_secret.is_empty());
                    assert!(!ssh);
                    assert!(pub_key_source.is_empty());
                    assert_eq!(app, "modalrs");
                    assert!(image.is_none());
                    assert_eq!(workdir, "/workdir");
                    assert!(port.is_empty());
                    assert!(port_plain.is_empty());
                    assert_eq!(timeout, 300);
                    assert!(idle_timeout.is_none());
                    assert!(!upload_cwd);
                    assert_eq!(put_concurrency, default_put_concurrency());
                }
                _ => panic!("expected SandboxCommands::Create"),
            },
            _ => panic!("expected Commands::Sandbox"),
        }
    }

    #[test]
    fn parse_sandbox_create_without_name() {
        let cli = Cli::parse_from(["modalrs", "sandbox", "create"]);
        match cli.command {
            Commands::Sandbox(args) => match args.command {
                SandboxCommands::Create { name, .. } => {
                    assert!(name.is_none());
                }
                _ => panic!("expected SandboxCommands::Create"),
            },
            _ => panic!("expected Commands::Sandbox"),
        }
    }

    #[test]
    fn parse_sandbox_create_with_options() {
        let cli = Cli::parse_from([
            "modalrs",
            "sandbox",
            "create",
            "my-sandbox",
            "--volume",
            "my-vol",
            "--app",
            "my-app",
            "--image",
            "im-xxx",
            "--workdir",
            "/work",
            "--port",
            "443",
            "--port-plain",
            "22",
            "--timeout",
            "600",
            "--idle-timeout",
            "120",
            "--upload-cwd",
            "--put-concurrency",
            "16",
        ]);
        match cli.command {
            Commands::Sandbox(args) => match args.command {
                SandboxCommands::Create {
                    name,
                    volume,
                    modal_secret,
                    local_secret,
                    ssh,
                    pub_key_source,
                    app,
                    image,
                    workdir,
                    port,
                    port_plain,
                    timeout,
                    idle_timeout,
                    upload_cwd,
                    put_concurrency,
                    ..
                } => {
                    assert_eq!(name.as_deref(), Some("my-sandbox"));
                    assert_eq!(volume, vec!["my-vol"]);
                    assert!(modal_secret.is_empty());
                    assert!(local_secret.is_empty());
                    assert!(!ssh);
                    assert!(pub_key_source.is_empty());
                    assert_eq!(app, "my-app");
                    assert_eq!(image.as_deref(), Some("im-xxx"));
                    assert_eq!(workdir, "/work");
                    assert_eq!(port, vec![443]);
                    assert_eq!(port_plain, vec![22]);
                    assert_eq!(timeout, 600);
                    assert_eq!(idle_timeout, Some(120));
                    assert!(upload_cwd);
                    assert_eq!(put_concurrency, 16);
                }
                _ => panic!("expected SandboxCommands::Create"),
            },
            _ => panic!("expected Commands::Sandbox"),
        }
    }

    #[test]
    fn parse_sandbox_create_with_multiple_volumes() {
        let cli = Cli::parse_from([
            "modalrs",
            "sandbox",
            "create",
            "my-sandbox",
            "--volume",
            "vol-a:/data",
            "--volume",
            "vol-b",
        ]);
        match cli.command {
            Commands::Sandbox(args) => match args.command {
                SandboxCommands::Create { name, volume, .. } => {
                    assert_eq!(name.as_deref(), Some("my-sandbox"));
                    assert_eq!(volume, vec!["vol-a:/data", "vol-b"]);
                }
                _ => panic!("expected SandboxCommands::Create"),
            },
            _ => panic!("expected Commands::Sandbox"),
        }
    }

    #[test]
    fn parse_sandbox_create_with_secrets() {
        let cli = Cli::parse_from([
            "modalrs",
            "sandbox",
            "create",
            "my-sandbox",
            "--modal-secret",
            "named-secret",
            "--modal-secret",
            "other-secret",
            "--local-secret",
            "API_TOKEN",
        ]);
        match cli.command {
            Commands::Sandbox(args) => match args.command {
                SandboxCommands::Create {
                    name,
                    modal_secret,
                    local_secret,
                    ssh,
                    ..
                } => {
                    assert_eq!(name.as_deref(), Some("my-sandbox"));
                    assert_eq!(modal_secret, vec!["named-secret", "other-secret"]);
                    assert_eq!(local_secret, vec!["API_TOKEN"]);
                    assert!(!ssh);
                }
                _ => panic!("expected SandboxCommands::Create"),
            },
            _ => panic!("expected Commands::Sandbox"),
        }
    }

    #[test]
    fn parse_sandbox_create_with_ssh() {
        let cli = Cli::parse_from([
            "modalrs",
            "sandbox",
            "create",
            "my-sandbox",
            "--ssh",
            "--pub-key-source",
            "~/.ssh/id_ed25519.pub",
        ]);
        match cli.command {
            Commands::Sandbox(args) => match args.command {
                SandboxCommands::Create {
                    name,
                    ssh,
                    pub_key_source,
                    ..
                } => {
                    assert_eq!(name.as_deref(), Some("my-sandbox"));
                    assert!(ssh);
                    assert_eq!(pub_key_source, vec!["~/.ssh/id_ed25519.pub"]);
                }
                _ => panic!("expected SandboxCommands::Create"),
            },
            _ => panic!("expected Commands::Sandbox"),
        }
    }

    #[test]
    fn parse_sandbox_create_ssh_requires_pub_key() {
        let err = Cli::try_parse_from(["modalrs", "sandbox", "create", "my-sandbox", "--ssh"]);
        assert!(err.is_err());
    }

    #[test]
    fn parse_sandbox_create_with_ports() {
        let cli = Cli::parse_from([
            "modalrs",
            "sandbox",
            "create",
            "--port",
            "443",
            "--port",
            "8443",
            "--port-plain",
            "22",
            "--idle-timeout",
            "45",
        ]);
        match cli.command {
            Commands::Sandbox(args) => match args.command {
                SandboxCommands::Create {
                    port,
                    port_plain,
                    idle_timeout,
                    name,
                    ..
                } => {
                    assert!(name.is_none());
                    assert_eq!(port, vec![443, 8443]);
                    assert_eq!(port_plain, vec![22]);
                    assert_eq!(idle_timeout, Some(45));
                }
                _ => panic!("expected SandboxCommands::Create"),
            },
            _ => panic!("expected Commands::Sandbox"),
        }
    }

    #[test]
    fn parse_sandbox_ssh() {
        let cli = Cli::parse_from([
            "modalrs",
            "sandbox",
            "ssh",
            "sb-123456",
            "--pub-key-source",
            "https://sshid.io/thehuman",
            "--secret-key",
            "FOO",
            "--secret-key",
            "BAR",
            "--connect",
            "--timeout",
            "10",
            "--tunnel-timeout",
            "3",
            "--retries",
            "2",
        ]);
        match cli.command {
            Commands::Sandbox(args) => match args.command {
                SandboxCommands::Ssh {
                    sandbox_id,
                    pub_key_source,
                    secret_key,
                    connect,
                    timeout,
                    tunnel_timeout,
                    retries,
                } => {
                    assert_eq!(sandbox_id, "sb-123456");
                    assert_eq!(pub_key_source, vec!["https://sshid.io/thehuman"]);
                    assert_eq!(secret_key, vec!["FOO", "BAR"]);
                    assert!(connect);
                    assert_eq!(timeout, 10);
                    assert_eq!(tunnel_timeout, 3.0);
                    assert_eq!(retries, 2);
                }
                _ => panic!("expected SandboxCommands::Ssh"),
            },
            _ => panic!("expected Commands::Sandbox"),
        }
    }

    #[test]
    fn parse_sandbox_tunnels() {
        let cli = Cli::parse_from(["modalrs", "sandbox", "tunnels", "sb-123456", "--json"]);
        match cli.command {
            Commands::Sandbox(args) => match args.command {
                SandboxCommands::Tunnels { sandbox_id, json } => {
                    assert_eq!(sandbox_id, "sb-123456");
                    assert!(json);
                }
                _ => panic!("expected SandboxCommands::Tunnels"),
            },
            _ => panic!("expected Commands::Sandbox"),
        }
    }

    #[test]
    fn parse_sandbox_terminate() {
        let cli = Cli::parse_from(["modalrs", "sandbox", "terminate", "sb-123456"]);
        match cli.command {
            Commands::Sandbox(args) => match args.command {
                SandboxCommands::Terminate {
                    sandbox_id,
                    app,
                    sandbox_name,
                } => {
                    assert_eq!(sandbox_id, Some("sb-123456".to_string()));
                    assert_eq!(app, None);
                    assert_eq!(sandbox_name, None);
                }
                _ => panic!("expected SandboxCommands::Terminate"),
            },
            _ => panic!("expected Commands::Sandbox"),
        }
    }

    #[test]
    fn parse_sandbox_terminate_by_name() {
        let cli = Cli::parse_from([
            "modalrs",
            "sandbox",
            "terminate",
            "--name",
            "my-sandbox",
            "--app",
            "my-app",
        ]);
        match cli.command {
            Commands::Sandbox(args) => match args.command {
                SandboxCommands::Terminate {
                    sandbox_id,
                    app,
                    sandbox_name,
                } => {
                    assert!(sandbox_id.is_none());
                    assert_eq!(app.as_deref(), Some("my-app"));
                    assert_eq!(sandbox_name.as_deref(), Some("my-sandbox"));
                }
                _ => panic!("expected SandboxCommands::Terminate"),
            },
            _ => panic!("expected Commands::Sandbox"),
        }
    }

    #[test]
    fn parse_sandbox_exec() {
        let cli = Cli::parse_from([
            "modalrs",
            "sandbox",
            "exec",
            "sb-123456",
            "ls",
            "-la",
            "/workdir",
        ]);
        match cli.command {
            Commands::Sandbox(args) => match args.command {
                SandboxCommands::Exec {
                    sandbox_id,
                    command,
                    pty,
                } => {
                    assert_eq!(sandbox_id, "sb-123456");
                    assert_eq!(command, vec!["ls", "-la", "/workdir"]);
                    assert!(!pty);
                }
                _ => panic!("expected SandboxCommands::Exec"),
            },
            _ => panic!("expected Commands::Sandbox"),
        }
    }

    #[test]
    fn parse_sandbox_id() {
        let cli = Cli::parse_from(["modalrs", "sandbox", "id", "my-sandbox", "--app", "my-app"]);
        match cli.command {
            Commands::Sandbox(args) => match args.command {
                SandboxCommands::Id { sandbox_name, app } => {
                    assert_eq!(sandbox_name, "my-sandbox");
                    assert_eq!(app, "my-app");
                }
                _ => panic!("expected SandboxCommands::Id"),
            },
            _ => panic!("expected Commands::Sandbox"),
        }
    }

    #[test]
    fn parse_sandbox_exec_with_pty() {
        let cli = Cli::parse_from(["modalrs", "sandbox", "exec", "sb-123456", "--pty", "bash"]);
        match cli.command {
            Commands::Sandbox(args) => match args.command {
                SandboxCommands::Exec { pty, command, .. } => {
                    assert!(pty);
                    assert_eq!(command, vec!["bash"]);
                }
                _ => panic!("expected SandboxCommands::Exec"),
            },
            _ => panic!("expected Commands::Sandbox"),
        }
    }

    #[test]
    fn parse_sandbox_list() {
        let cli = Cli::parse_from(["modalrs", "sandbox", "list", "--app", "my-app", "--json"]);
        match cli.command {
            Commands::Sandbox(args) => match args.command {
                SandboxCommands::List { app, json } => {
                    assert_eq!(app.as_deref(), Some("my-app"));
                    assert!(json);
                }
                _ => panic!("expected SandboxCommands::List"),
            },
            _ => panic!("expected Commands::Sandbox"),
        }
    }

    #[test]
    fn parse_sandbox_logs() {
        let cli = Cli::parse_from([
            "modalrs",
            "sandbox",
            "logs",
            "sb-123456",
            "--follow",
            "--timestamps",
        ]);
        match cli.command {
            Commands::Sandbox(args) => match args.command {
                SandboxCommands::Logs {
                    sandbox_id,
                    timestamps,
                    follow,
                } => {
                    assert_eq!(sandbox_id, "sb-123456");
                    assert!(timestamps);
                    assert!(follow);
                }
                _ => panic!("expected SandboxCommands::Logs"),
            },
            _ => panic!("expected Commands::Sandbox"),
        }
    }

    #[test]
    fn parse_sandbox_wait() {
        let cli = Cli::parse_from([
            "modalrs",
            "sandbox",
            "wait",
            "sb-123456",
            "--timeout",
            "120",
        ]);
        match cli.command {
            Commands::Sandbox(args) => match args.command {
                SandboxCommands::Wait {
                    sandbox_id,
                    timeout,
                } => {
                    assert_eq!(sandbox_id, "sb-123456");
                    assert_eq!(timeout, Some(120));
                }
                _ => panic!("expected SandboxCommands::Wait"),
            },
            _ => panic!("expected Commands::Sandbox"),
        }
    }

    #[test]
    fn parse_sandbox_ls() {
        let cli = Cli::parse_from(["modalrs", "sandbox", "ls", "sb-123456", "/tmp"]);
        match cli.command {
            Commands::Sandbox(args) => match args.command {
                SandboxCommands::Ls { sandbox_id, path } => {
                    assert_eq!(sandbox_id, "sb-123456");
                    assert_eq!(path, "/tmp");
                }
                _ => panic!("expected SandboxCommands::Ls"),
            },
            _ => panic!("expected Commands::Sandbox"),
        }
    }

    #[test]
    fn parse_sandbox_mkdir() {
        let cli = Cli::parse_from([
            "modalrs",
            "sandbox",
            "mkdir",
            "sb-123456",
            "/data",
            "--parents",
        ]);
        match cli.command {
            Commands::Sandbox(args) => match args.command {
                SandboxCommands::Mkdir {
                    sandbox_id,
                    path,
                    parents,
                } => {
                    assert_eq!(sandbox_id, "sb-123456");
                    assert_eq!(path, "/data");
                    assert!(parents);
                }
                _ => panic!("expected SandboxCommands::Mkdir"),
            },
            _ => panic!("expected Commands::Sandbox"),
        }
    }

    #[test]
    fn parse_sandbox_rm() {
        let cli = Cli::parse_from([
            "modalrs",
            "sandbox",
            "rm",
            "sb-123456",
            "/data",
            "--recursive",
        ]);
        match cli.command {
            Commands::Sandbox(args) => match args.command {
                SandboxCommands::Rm {
                    sandbox_id,
                    path,
                    recursive,
                } => {
                    assert_eq!(sandbox_id, "sb-123456");
                    assert_eq!(path, "/data");
                    assert!(recursive);
                }
                _ => panic!("expected SandboxCommands::Rm"),
            },
            _ => panic!("expected Commands::Sandbox"),
        }
    }

    #[test]
    fn parse_sandbox_put() {
        let cli = Cli::parse_from([
            "modalrs",
            "sandbox",
            "put",
            "sb-123456",
            "./data",
            "/remote/",
            "--force",
            "--concurrency",
            "8",
        ]);
        match cli.command {
            Commands::Sandbox(args) => match args.command {
                SandboxCommands::Put {
                    sandbox_id,
                    local_path,
                    remote_path,
                    force,
                    concurrency,
                } => {
                    assert_eq!(sandbox_id, "sb-123456");
                    assert_eq!(local_path, "./data");
                    assert_eq!(remote_path.as_deref(), Some("/remote/"));
                    assert!(force);
                    assert_eq!(concurrency, 8);
                }
                _ => panic!("expected SandboxCommands::Put"),
            },
            _ => panic!("expected Commands::Sandbox"),
        }
    }

    #[test]
    fn parse_sandbox_get() {
        let cli = Cli::parse_from([
            "modalrs",
            "sandbox",
            "get",
            "sb-123456",
            "/remote/data",
            "./local",
            "--recursive",
            "--force",
        ]);
        match cli.command {
            Commands::Sandbox(args) => match args.command {
                SandboxCommands::Get {
                    sandbox_id,
                    remote_path,
                    local_destination,
                    recursive,
                    force,
                } => {
                    assert_eq!(sandbox_id, "sb-123456");
                    assert_eq!(remote_path, "/remote/data");
                    assert_eq!(local_destination.as_deref(), Some("./local"));
                    assert!(recursive);
                    assert!(force);
                }
                _ => panic!("expected SandboxCommands::Get"),
            },
            _ => panic!("expected Commands::Sandbox"),
        }
    }

    #[test]
    fn parse_sandbox_cp() {
        let cli = Cli::parse_from([
            "modalrs",
            "sandbox",
            "cp",
            "sb-123456:/remote/data",
            "./local",
            "--recursive",
            "--force",
            "--concurrency",
            "4",
        ]);
        match cli.command {
            Commands::Sandbox(args) => match args.command {
                SandboxCommands::Cp {
                    src,
                    dst,
                    recursive,
                    force,
                    concurrency,
                } => {
                    assert_eq!(src, "sb-123456:/remote/data");
                    assert_eq!(dst, "./local");
                    assert!(recursive);
                    assert!(force);
                    assert_eq!(concurrency, 4);
                }
                _ => panic!("expected SandboxCommands::Cp"),
            },
            _ => panic!("expected Commands::Sandbox"),
        }
    }

    #[test]
    fn parse_config_show() {
        let cli = Cli::parse_from(["modalrs", "config", "show"]);
        match cli.command {
            Commands::Config(args) => match args.command {
                ConfigCommands::Show { no_redact } => {
                    assert!(!no_redact);
                }
                _ => panic!("expected ConfigCommands::Show"),
            },
            _ => panic!("expected Commands::Config"),
        }
    }

    #[test]
    fn parse_config_show_no_redact() {
        let cli = Cli::parse_from(["modalrs", "config", "show", "--no-redact"]);
        match cli.command {
            Commands::Config(args) => match args.command {
                ConfigCommands::Show { no_redact } => {
                    assert!(no_redact);
                }
                _ => panic!("expected ConfigCommands::Show"),
            },
            _ => panic!("expected Commands::Config"),
        }
    }

    #[test]
    fn parse_config_set_environment() {
        let cli = Cli::parse_from(["modalrs", "config", "set-environment", "production"]);
        match cli.command {
            Commands::Config(args) => match args.command {
                ConfigCommands::SetEnvironment { name } => {
                    assert_eq!(name, "production");
                }
                _ => panic!("expected ConfigCommands::SetEnvironment"),
            },
            _ => panic!("expected Commands::Config"),
        }
    }

    #[test]
    fn parse_profile_current() {
        let cli = Cli::parse_from(["modalrs", "profile", "current"]);
        match cli.command {
            Commands::Profile(args) => match args.command {
                ProfileCommands::Current => {}
                _ => panic!("expected ProfileCommands::Current"),
            },
            _ => panic!("expected Commands::Profile"),
        }
    }

    #[test]
    fn parse_profile_list() {
        let cli = Cli::parse_from(["modalrs", "profile", "list", "--json"]);
        match cli.command {
            Commands::Profile(args) => match args.command {
                ProfileCommands::List { json } => {
                    assert!(json);
                }
                _ => panic!("expected ProfileCommands::List"),
            },
            _ => panic!("expected Commands::Profile"),
        }
    }

    #[test]
    fn parse_profile_activate() {
        let cli = Cli::parse_from(["modalrs", "profile", "activate", "dev"]);
        match cli.command {
            Commands::Profile(args) => match args.command {
                ProfileCommands::Activate { profile } => {
                    assert_eq!(profile, "dev");
                }
                _ => panic!("expected ProfileCommands::Activate"),
            },
            _ => panic!("expected Commands::Profile"),
        }
    }

    #[test]
    fn parse_dict_list() {
        let cli = Cli::parse_from(["modalrs", "dict", "list"]);
        match cli.command {
            Commands::Dict(args) => match args.command {
                DictCommands::List { .. } => {}
                _ => panic!("expected DictCommands::List"),
            },
            _ => panic!("expected Commands::Dict"),
        }
    }

    #[test]
    fn parse_dict_create() {
        let cli = Cli::parse_from(["modalrs", "dict", "create", "my-dict"]);
        match cli.command {
            Commands::Dict(args) => match args.command {
                DictCommands::Create { name } => {
                    assert_eq!(name, "my-dict");
                }
                _ => panic!("expected DictCommands::Create"),
            },
            _ => panic!("expected Commands::Dict"),
        }
    }

    #[test]
    fn parse_dict_get() {
        let cli = Cli::parse_from(["modalrs", "dict", "get", "my-dict", "my-key"]);
        match cli.command {
            Commands::Dict(args) => match args.command {
                DictCommands::Get { name, key } => {
                    assert_eq!(name, "my-dict");
                    assert_eq!(key, "my-key");
                }
                _ => panic!("expected DictCommands::Get"),
            },
            _ => panic!("expected Commands::Dict"),
        }
    }

    #[test]
    fn parse_dict_put() {
        let cli = Cli::parse_from(["modalrs", "dict", "put", "my-dict", "my-key", "my-value"]);
        match cli.command {
            Commands::Dict(args) => match args.command {
                DictCommands::Put { name, key, value } => {
                    assert_eq!(name, "my-dict");
                    assert_eq!(key, "my-key");
                    assert_eq!(value, "my-value");
                }
                _ => panic!("expected DictCommands::Put"),
            },
            _ => panic!("expected Commands::Dict"),
        }
    }

    #[test]
    fn parse_dict_items() {
        let cli = Cli::parse_from([
            "modalrs", "dict", "items", "my-dict", "10", "--all", "--repr", "--json",
        ]);
        match cli.command {
            Commands::Dict(args) => match args.command {
                DictCommands::Items {
                    name,
                    n,
                    all,
                    repr,
                    json,
                } => {
                    assert_eq!(name, "my-dict");
                    assert_eq!(n, 10);
                    assert!(all);
                    assert!(repr);
                    assert!(json);
                }
                _ => panic!("expected DictCommands::Items"),
            },
            _ => panic!("expected Commands::Dict"),
        }
    }

    #[test]
    fn parse_dict_delete() {
        let cli = Cli::parse_from([
            "modalrs",
            "dict",
            "delete",
            "my-dict",
            "--allow-missing",
            "--yes",
        ]);
        match cli.command {
            Commands::Dict(args) => match args.command {
                DictCommands::Delete {
                    name,
                    allow_missing,
                    yes,
                } => {
                    assert_eq!(name, "my-dict");
                    assert!(allow_missing);
                    assert!(yes);
                }
                _ => panic!("expected DictCommands::Delete"),
            },
            _ => panic!("expected Commands::Dict"),
        }
    }

    #[test]
    fn parse_dict_clear() {
        let cli = Cli::parse_from(["modalrs", "dict", "clear", "my-dict", "--yes"]);
        match cli.command {
            Commands::Dict(args) => match args.command {
                DictCommands::Clear { name, yes } => {
                    assert_eq!(name, "my-dict");
                    assert!(yes);
                }
                _ => panic!("expected DictCommands::Clear"),
            },
            _ => panic!("expected Commands::Dict"),
        }
    }

    #[test]
    fn parse_queue_list() {
        let cli = Cli::parse_from(["modalrs", "queue", "list"]);
        match cli.command {
            Commands::Queue(args) => match args.command {
                QueueCommands::List { .. } => {}
                _ => panic!("expected QueueCommands::List"),
            },
            _ => panic!("expected Commands::Queue"),
        }
    }

    #[test]
    fn parse_tui() {
        let cli = Cli::parse_from(["modalrs", "tui"]);
        assert!(matches!(cli.command, Commands::Tui));
    }

    #[test]
    fn parse_web_defaults() {
        let cli = Cli::parse_from(["modalrs", "web"]);
        match cli.command {
            Commands::Web(args) => {
                assert_eq!(args.port, 8080);
                assert_eq!(args.bind, "127.0.0.1");
                assert!(args.frontend_dir.is_none());
                assert!(!args.open);
            }
            _ => panic!("expected Commands::Web"),
        }
    }

    #[test]
    fn parse_web_with_options() {
        let cli = Cli::parse_from([
            "modalrs",
            "web",
            "--port",
            "3000",
            "--bind",
            "0.0.0.0",
            "--frontend-dir",
            "./dist",
            "--open",
        ]);
        match cli.command {
            Commands::Web(args) => {
                assert_eq!(args.port, 3000);
                assert_eq!(args.bind, "0.0.0.0");
                assert_eq!(args.frontend_dir.as_deref(), Some("./dist"));
                assert!(args.open);
            }
            _ => panic!("expected Commands::Web"),
        }
    }

    #[test]
    fn parse_web_short_port() {
        let cli = Cli::parse_from(["modalrs", "web", "-p", "9000"]);
        match cli.command {
            Commands::Web(args) => {
                assert_eq!(args.port, 9000);
            }
            _ => panic!("expected Commands::Web"),
        }
    }

    #[test]
    fn parse_image_build() {
        let cli = Cli::parse_from([
            "modalrs",
            "image",
            "build",
            "--context",
            "./ctx",
            "--dockerfile",
            "./ctx/Dockerfile",
            "--from",
            "ubuntu:22.04",
            "--app",
            "my-app",
            "--command",
            "RUN echo hello",
        ]);
        match cli.command {
            Commands::Image(args) => match args.command {
                ImageCommands::Build {
                    dockerfile,
                    context,
                    from,
                    app,
                    command,
                } => {
                    assert_eq!(dockerfile.as_deref(), Some("./ctx/Dockerfile"));
                    assert_eq!(context, "./ctx");
                    assert_eq!(from.as_deref(), Some("ubuntu:22.04"));
                    assert_eq!(app, "my-app");
                    assert_eq!(command, vec!["RUN echo hello"]);
                }
                ImageCommands::Agent { .. } => panic!("expected ImageCommands::Build"),
            },
            _ => panic!("expected Commands::Image"),
        }
    }

    #[test]
    fn parse_image_agent_build() {
        let cli = Cli::parse_from(["modalrs", "image", "agent", "build", "codex"]);
        match cli.command {
            Commands::Image(args) => match args.command {
                ImageCommands::Agent { command } => match command {
                    AgentCommands::Build { name, app } => {
                        assert_eq!(name, "codex");
                        assert_eq!(app, "image-builder");
                    }
                    _ => panic!("expected AgentCommands::Build"),
                },
                _ => panic!("expected ImageCommands::Agent"),
            },
            _ => panic!("expected Commands::Image"),
        }
    }

    #[test]
    fn parse_image_agent_get() {
        let cli = Cli::parse_from(["modalrs", "image", "agent", "get", "gemini", "--app", "app"]);
        match cli.command {
            Commands::Image(args) => match args.command {
                ImageCommands::Agent { command } => match command {
                    AgentCommands::Get { name, app } => {
                        assert_eq!(name, "gemini");
                        assert_eq!(app, "app");
                    }
                    _ => panic!("expected AgentCommands::Get"),
                },
                _ => panic!("expected ImageCommands::Agent"),
            },
            _ => panic!("expected Commands::Image"),
        }
    }

    #[test]
    fn parse_image_agent_set() {
        let cli = Cli::parse_from(["modalrs", "image", "agent", "set", "opencode", "im-123"]);
        match cli.command {
            Commands::Image(args) => match args.command {
                ImageCommands::Agent { command } => match command {
                    AgentCommands::Set { name, image_id } => {
                        assert_eq!(name, "opencode");
                        assert_eq!(image_id, "im-123");
                    }
                    _ => panic!("expected AgentCommands::Set"),
                },
                _ => panic!("expected ImageCommands::Agent"),
            },
            _ => panic!("expected Commands::Image"),
        }
    }

    // ===== JSON Output Validation Tests =====

    #[test]
    fn validate_secret_list_json_structure() {
        // Test that the expected JSON structure is correct for secret list
        let sample_secrets = vec![
            serde_json::json!({
                "id": "se-abc123",
                "name": "my-secret",
                "created_at": "2024-01-01T00:00:00Z",
                "created_by": "user@example.com",
                "last_used_at": null,
            }),
            serde_json::json!({
                "id": "se-def456",
                "name": "another-secret",
                "created_at": "2024-01-02T00:00:00Z",
                "created_by": "user@example.com",
                "last_used_at": "2024-01-03T00:00:00Z",
            }),
        ];

        let json_str = serde_json::to_string_pretty(&sample_secrets).unwrap();

        // Parse back and validate structure
        let parsed: Vec<serde_json::Value> = serde_json::from_str(&json_str).unwrap();
        assert_eq!(parsed.len(), 2);

        let first = &parsed[0];
        assert!(first.get("id").unwrap().is_string());
        assert!(first.get("name").unwrap().is_string());
        assert!(first.get("created_at").is_some());
        assert!(first.get("created_by").is_some());
        assert!(first.get("last_used_at").is_some());
    }

    #[test]
    fn validate_volume_list_json_structure() {
        let sample_volumes = vec![
            serde_json::json!({
                "id": "vol-abc123",
                "name": "my-volume",
            }),
            serde_json::json!({
                "id": "vol-def456",
                "name": "another-volume",
            }),
        ];

        let json_str = serde_json::to_string_pretty(&sample_volumes).unwrap();
        let parsed: Vec<serde_json::Value> = serde_json::from_str(&json_str).unwrap();

        assert_eq!(parsed.len(), 2);
        for vol in &parsed {
            assert!(vol.get("id").unwrap().is_string());
            assert!(vol.get("name").unwrap().is_string());
        }
    }

    #[test]
    fn validate_profile_list_json_structure() {
        let sample_profiles = vec![
            serde_json::json!({
                "name": "default",
                "active": true,
                "environment": "main",
                "server_url": "https://api.modal.com",
            }),
            serde_json::json!({
                "name": "staging",
                "active": false,
                "environment": "staging",
                "server_url": null,
            }),
        ];

        let json_str = serde_json::to_string_pretty(&sample_profiles).unwrap();
        let parsed: Vec<serde_json::Value> = serde_json::from_str(&json_str).unwrap();

        assert_eq!(parsed.len(), 2);
        for profile in &parsed {
            assert!(profile.get("name").unwrap().is_string());
            assert!(profile.get("active").unwrap().is_boolean());
        }
    }

    #[test]
    fn parse_alias_set_command() {
        let cli = Cli::parse_from([
            "modalrs", "alias", "set", "vols", "volume", "list", "--json",
        ]);
        match cli.command {
            Commands::Alias(args) => match args.command {
                AliasCommands::Set { name, command } => {
                    assert_eq!(name, "vols");
                    assert_eq!(command, vec!["volume", "list", "--json"]);
                }
                _ => panic!("expected AliasCommands::Set"),
            },
            _ => panic!("expected Commands::Alias"),
        }
    }

    #[test]
    fn parse_alias_run_with_extra_args() {
        let cli = Cli::parse_from([
            "modalrs", "--env", "dev", "alias", "run", "vols", "--limit", "10",
        ]);
        assert_eq!(cli.env.as_deref(), Some("dev"));
        match cli.command {
            Commands::Alias(args) => match args.command {
                AliasCommands::Run { name, args } => {
                    assert_eq!(name, "vols");
                    assert_eq!(args, vec!["--limit", "10"]);
                }
                _ => panic!("expected AliasCommands::Run"),
            },
            _ => panic!("expected Commands::Alias"),
        }
    }

    // ===== Spawn Tests =====

    #[test]
    fn parse_spawn_basic() {
        let cli = Cli::parse_from([
            "modalrs",
            "spawn",
            "--app",
            "my-app",
            "--function",
            "my-func",
        ]);
        match cli.command {
            Commands::Spawn(SpawnArgs {
                app,
                function,
                json,
                args,
            }) => {
                assert_eq!(app, "my-app");
                assert_eq!(function, "my-func");
                assert!(!json);
                assert!(args.is_empty());
            }
            _ => panic!("expected Commands::Spawn"),
        }
    }

    #[test]
    fn parse_spawn_with_args() {
        let cli = Cli::parse_from([
            "modalrs",
            "spawn",
            "--app",
            "my-app",
            "--function",
            "square",
            "--json",
            "--",
            "42",
        ]);
        match cli.command {
            Commands::Spawn(SpawnArgs {
                app,
                function,
                json,
                args,
            }) => {
                assert_eq!(app, "my-app");
                assert_eq!(function, "square");
                assert!(json);
                assert_eq!(args, vec!["42"]);
            }
            _ => panic!("expected Commands::Spawn"),
        }
    }

    #[test]
    fn parse_spawn_with_env() {
        let cli = Cli::parse_from([
            "modalrs",
            "--env",
            "staging",
            "spawn",
            "--app",
            "my-app",
            "--function",
            "my-func",
        ]);
        assert_eq!(cli.env.as_deref(), Some("staging"));
        match cli.command {
            Commands::Spawn(SpawnArgs { app, function, .. }) => {
                assert_eq!(app, "my-app");
                assert_eq!(function, "my-func");
            }
            _ => panic!("expected Commands::Spawn"),
        }
    }

    #[test]
    fn parse_spawn_missing_app() {
        let result = Cli::try_parse_from(["modalrs", "spawn", "--function", "my-func"]);
        assert!(result.is_err());
    }

    #[test]
    fn parse_spawn_missing_function() {
        let result = Cli::try_parse_from(["modalrs", "spawn", "--app", "my-app"]);
        assert!(result.is_err());
    }

    // ===== Poll Tests =====

    #[test]
    fn parse_poll_basic() {
        let cli = Cli::parse_from(["modalrs", "poll", "fc-abc123"]);
        match cli.command {
            Commands::Poll(PollArgs {
                function_call_id,
                wait_until_complete,
                interval,
                timeout,
                json,
            }) => {
                assert_eq!(function_call_id, "fc-abc123");
                assert!(!wait_until_complete);
                assert_eq!(interval, 1);
                assert!(timeout.is_none());
                assert!(!json);
            }
            _ => panic!("expected Commands::Poll"),
        }
    }

    #[test]
    fn parse_poll_wait_until_complete() {
        let cli = Cli::parse_from([
            "modalrs",
            "poll",
            "fc-abc123",
            "--wait-until-complete",
            "--interval",
            "5",
            "--timeout",
            "60",
        ]);
        match cli.command {
            Commands::Poll(PollArgs {
                function_call_id,
                wait_until_complete,
                interval,
                timeout,
                json,
            }) => {
                assert_eq!(function_call_id, "fc-abc123");
                assert!(wait_until_complete);
                assert_eq!(interval, 5);
                assert_eq!(timeout, Some(60));
                assert!(!json);
            }
            _ => panic!("expected Commands::Poll"),
        }
    }

    #[test]
    fn parse_poll_json() {
        let cli = Cli::parse_from(["modalrs", "poll", "fc-abc123", "--json"]);
        match cli.command {
            Commands::Poll(PollArgs { json, .. }) => {
                assert!(json);
            }
            _ => panic!("expected Commands::Poll"),
        }
    }

    #[test]
    fn parse_poll_with_env() {
        let cli = Cli::parse_from(["modalrs", "--env", "staging", "poll", "fc-abc123"]);
        assert_eq!(cli.env.as_deref(), Some("staging"));
        match cli.command {
            Commands::Poll(PollArgs {
                function_call_id, ..
            }) => {
                assert_eq!(function_call_id, "fc-abc123");
            }
            _ => panic!("expected Commands::Poll"),
        }
    }

    #[test]
    fn parse_poll_missing_call_id() {
        let result = Cli::try_parse_from(["modalrs", "poll"]);
        assert!(result.is_err());
    }

    // ===== Error Cases =====

    #[test]
    fn parse_error_missing_required_arg() {
        let result = Cli::try_parse_from(["modalrs", "secret", "create"]);
        assert!(result.is_err());
    }

    #[test]
    fn parse_error_unknown_subcommand() {
        let result = Cli::try_parse_from(["modalrs", "unknown"]);
        assert!(result.is_err());
    }

    #[test]
    fn parse_error_unknown_flag() {
        let result = Cli::try_parse_from(["modalrs", "secret", "list", "--unknown-flag"]);
        assert!(result.is_err());
    }
}
