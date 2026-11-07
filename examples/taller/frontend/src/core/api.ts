/** Same-origin transport. No admin credentials are attached to public endpoints. */
export class ApiError extends Error {
  constructor(
    readonly status: number,
    message: string,
  ) {
    super(message);
    this.name = "ApiError";
  }
}
export function createApiClient(
  getToken: () => string,
  onUnauthorized: () => void,
) {
  return async function request<T = any>(
    path: string,
    options: RequestInit = {},
  ): Promise<T> {
    const headers = new Headers(options.headers);
    if (options.body && !headers.has("Content-Type"))
      headers.set("Content-Type", "application/json");
    if (path.startsWith("/api/admin/"))
      headers.set("Authorization", `Bearer ${getToken()}`);
    const response = await fetch(path, {
      ...options,
      headers,
      signal: options.signal ?? AbortSignal.timeout(10000),
    });
    if (response.status === 401) onUnauthorized();
    let body: unknown;
    try {
      body = await response.json();
    } catch {
      throw new ApiError(
        response.status,
        `Respuesta no válida (${response.status})`,
      );
    }
    if (!response.ok) {
      const detail =
        body &&
        typeof body === "object" &&
        "detail" in body &&
        typeof body.detail === "string"
          ? body.detail
          : `Error ${response.status}`;
      throw new ApiError(response.status, detail);
    }
    return body as T;
  };
}
