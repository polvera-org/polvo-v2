# API rate limits

Each key may send 600 requests per minute. Above that, the API answers 429 with a `Retry-After`
header. Batch endpoints count as one request per item.
