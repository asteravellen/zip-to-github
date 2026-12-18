import { PouchlyApiClient } from "@pouchly/api-client";

const baseUrl = process.env.NEXT_PUBLIC_API_URL || "http://localhost:8080/api/v1";

export const apiClient = new PouchlyApiClient({ baseUrl });
