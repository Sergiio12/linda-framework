export const environment = {
  production: false,
  /** Relative by design: ng serve forwards /api through the development proxy. */
  apiBaseUrl: '/api/v1',
  /** Empty means same-origin. Set to the API origin only for a split-domain deployment. */
  actuatorBaseUrl: '',
} as const;
