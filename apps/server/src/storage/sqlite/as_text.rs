//! Ids and states are stored as plain text.

use rusqlite::ToSql;
use rusqlite::types::{FromSql, FromSqlError, FromSqlResult, ToSqlOutput, ValueRef};

use crate::types::{
    AgentId, ArmId, CostProvenance, ExtensionId, MessageRole, NotedTaskStatus, ProposalId,
    ProposalState, QueuedMessageId, ReceivedEventState, RequestId, RunId, RunOutcome, RunState,
    SpaceId, TaskId, ThreadId,
};

macro_rules! stored_as_text {
    ($($name:ident)*) => {$(
        impl ToSql for $name {
            fn to_sql(&self) -> rusqlite::Result<ToSqlOutput<'_>> {
                Ok(self.as_str().into())
            }
        }

        impl FromSql for $name {
            fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
                Self::try_from(value.as_str()?)
                    .map_err(Into::into)
                    .map_err(FromSqlError::Other)
            }
        }
    )*};
}

stored_as_text! {
    AgentId ArmId ExtensionId ProposalId QueuedMessageId RequestId RunId SpaceId TaskId ThreadId
    CostProvenance MessageRole NotedTaskStatus ProposalState ReceivedEventState RunOutcome RunState
}
