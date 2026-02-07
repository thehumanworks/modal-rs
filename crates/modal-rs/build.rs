use std::io::Result;

fn main() -> Result<()> {
    tonic_prost_build::configure()
        .build_server(true)
        .build_client(true)
        .compile_protos(
            &["src/task_command_router.proto", "src/api.proto"],
            &["src"],
        )?;
    Ok(())
}
