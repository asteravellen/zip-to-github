export type ApprovalStatus = "pending" | "approved" | "denied" | "expired";
export interface PendingToolApproval {
  id: string;
  serverId: string;
  toolName: string;
  riskLevel: "read_only" | "write_local" | "network" | "privileged";
  status: ApprovalStatus;
}
