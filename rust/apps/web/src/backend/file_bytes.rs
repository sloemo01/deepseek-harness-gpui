//! `workspaceFiles/readBytes`. DSH's own window names the file `path` and reads
//! its bytes as a list of numbers. The pages of 0.4.0 name it `location` and
//! take only real bytes, which travel beside the answer.

use std::sync::Arc;

use async_trait::async_trait;
use bytes::Bytes;
use dsh_api_gateway::unary::{PathSegment, RpcAttachment};
use dsh_api_gateway::units::u001::error::RemoteFailure;
use dsh_api_gateway::units::u001::gateway::{
    GatewayInvocation, RegisteredRemoteMethod, RemoteMethodHandler, TypertGatewayDispatcher,
};
use serde_json::Value;

use dsh_api_workspace_files::units::u008b::WorkspaceFileBytes;

use super::{BrowserBackend, decode, decode_optional, descriptor, encode, named_file};
use crate::workspace_files::{ByteReadOptions, WorkspaceFileScopeWire, WorkspaceFilesHost};

const LOCATION: usize = 3;

struct ReadBytes {
    backend: Arc<BrowserBackend>,
    host: Arc<WorkspaceFilesHost>,
}

impl ReadBytes {
    async fn read(&self, args: &[Value]) -> Result<WorkspaceFileBytes, RemoteFailure> {
        let scope: WorkspaceFileScopeWire = decode(args, 0, "workspaceFiles/readBytes scope")?;
        let path = named_file(args, LOCATION, "workspaceFiles/readBytes path")?;
        let options: Option<ByteReadOptions> =
            decode_optional(args, 2, "workspaceFiles/readBytes options")?;
        let root = self.backend.workspace_file_root(&scope).await?;
        self.host.read_bytes(root, path, options).await
    }
}

#[async_trait]
impl RemoteMethodHandler for ReadBytes {
    async fn invoke(
        &self,
        args: Vec<Value>,
        _invocation: Arc<GatewayInvocation>,
    ) -> Result<Value, RemoteFailure> {
        encode(self.read(&args).await?)
    }

    async fn invoke_binary(
        &self,
        args: Vec<Value>,
        invocation: Arc<GatewayInvocation>,
    ) -> Result<(Value, Vec<RpcAttachment>), RemoteFailure> {
        if args.get(LOCATION).is_none_or(Value::is_null) {
            return Ok((self.invoke(args, invocation).await?, Vec::new()));
        }
        let mut read = self.read(&args).await?;
        let bytes = Bytes::from(std::mem::take(&mut read.data));
        let mut value = encode(read)?;
        value["data"] = Value::Null;
        Ok((value, vec![RpcAttachment { path: vec![PathSegment::Key("data".to_owned())], bytes }]))
    }
}

pub(super) fn register(
    dispatcher: &mut TypertGatewayDispatcher,
    backend: &Arc<BrowserBackend>,
    host: &Arc<WorkspaceFilesHost>,
) {
    let parameters = vec!["workspaceFileScope", "path", "options", "location"];
    dispatcher.register(RegisteredRemoteMethod {
        descriptor: descriptor("workspaceFiles", "readBytes", parameters, false),
        resources: Vec::new(),
        handler: Arc::new(ReadBytes { backend: backend.clone(), host: host.clone() }),
    });
}
