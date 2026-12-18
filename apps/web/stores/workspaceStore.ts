export interface WorkspaceUiState {
  workspaceId: string | null;
  activeConversationId: string | null;
  activeProviderId: string;
  activeModelId: string;
  sidebarOpen: boolean;
}

export const defaultWorkspaceState: WorkspaceUiState = {
  workspaceId: null,
  activeConversationId: null,
  activeProviderId: "gemini",
  activeModelId: "gemini-2.5-flash",
  sidebarOpen: true,
};
