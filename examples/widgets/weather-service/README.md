# Weather service widget (Milestone W example)

A service-widget contract whose data comes from an API-key weather
service. The contract declares capabilities/permissions and a
credential *reference* (`weather-api-key`) only — the key itself
lives in the OS credential store and is used solely by the local
backend. The frontend receives temperature/condition values, never
the key. See `docs/rice/widget-sdk.md`.
