export const environment = {
  production: true,
  /** Keep relative for same-origin hosting; use https://api.example.com/api/v1 when split. */
  apiBaseUrl: '/api/v1',
  /** Keep empty for same-origin hosting; use https://api.example.com when split. */
  actuatorBaseUrl: '',
} as const;
