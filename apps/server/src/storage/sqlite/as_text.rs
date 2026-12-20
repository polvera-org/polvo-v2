//! Ids are stored as plain text.

use rusqlite::ToSql;
use rusqlite::types::{FromSql, FromSqlResult, ToSqlOutput, ValueRef};

use crate::types::{
    AgentId, AttemptId, NodeId, PlanRunId, ProposalId, RequestId, RunId, SpaceId, ThreadId,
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
                Ok(value.as_str()?.into())
            }
        }
    )*};
}

stored_as_text! { AgentId AttemptId NodeId PlanRunId ProposalId RequestId RunId SpaceId ThreadId }
