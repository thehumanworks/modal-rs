use std::error::Error;

fn main() -> Result<(), Box<dyn Error>> {
    let protoc_path = protoc_bin_vendored::protoc_bin_path()?;
    // SAFETY: build scripts run single-threaded for this process before protobuf compilation.
    unsafe { std::env::set_var("PROTOC", protoc_path) };
    let protoc_include = protoc_bin_vendored::include_path()?;

    tonic_prost_build::configure()
        .build_server(true)
        .build_client(true)
        .compile_protos(
            &["src/task_command_router.proto", "src/api.proto"],
            &[
                "src",
                protoc_include
                    .to_str()
                    .ok_or("invalid protoc include path")?,
            ],
        )?;

    Ok(())
}
