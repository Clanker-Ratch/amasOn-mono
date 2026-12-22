# Shipments API for companies

How a company customer registers shipments from its own systems. The rules are in [specification.md](specification.md#shipments-from-a-companys-systems).

You need an active customer account of type `company` that amaSón's administration has approved to pay by invoice. Sign up as a company, then ask for the approval. The examples use the `dev` address and Bash.

## 1. Log in

```bash
API=https://dev.amas0n.me/api/v1

curl -s "$API/auth/login" -H 'Content-Type: application/json' \
  -d '{"email": "shipping@company.example", "password": "your password", "client": "mobile"}'
```

```json
{"access_token": "eyJ...", "expires_in": 900, "refresh_token": "eyJ..."}
```

`"client": "mobile"` is for every client that is not a browser: it returns the refresh token in the answer. Send the access token on every request. It lasts 15 minutes; get a new one with `POST /auth/refresh` and `{"refresh_token": "eyJ..."}`. The refresh token lasts 8 hours, then log in again.

## 2. Register a shipment

```bash
TOKEN=eyJ...

curl -s "$API/account/shipments" -H "Authorization: Bearer $TOKEN" \
  -H 'Content-Type: application/json' \
  -d '{
    "type": "parcel",
    "weight_grams": 500, "length_cm": 20, "width_cm": 14, "height_cm": 10,
    "sender_name": "Nexo Sur", "sender_address": "Calle Larios 1, 29001 Málaga",
    "recipient_name": "Ana Ruiz", "recipient_address": "Calle Mayor 2",
    "recipient_postal_code": "28013", "recipient_city": "Madrid",
    "recipient_email": "ana@example.com", "recipient_phone": "600000000"
  }'
```

```json
{"tracking_code": "AMS-0123456789ABCDEF", "status": "paid", "amount_cents": 290}
```

`type` is `parcel` or `letter`. `recipient_email` and `recipient_phone` are optional. `amount_cents` is the price without VAT. There is nothing to pay now: the shipment is billed by invoice.

Every accepted request creates a new shipment. If a request ends without an answer, look at `GET /account/shipments` before sending it again.

## 3. Print the label

```bash
curl -s "$API/account/shipments/AMS-0123456789ABCDEF/label" \
  -H "Authorization: Bearer $TOKEN" -o label.html
```

The label is an HTML page with the QR code. Print it and stick it on the parcel.

## Errors

Errors have the format of [ADR 0004](adr/0004-api-error-format.md).

| Status | Meaning |
|---|---|
| 400 | A field is missing, unknown or not valid. `customer_id` is not accepted: the shipment is always yours |
| 401 | The access token is missing or expired |
| 403 | The account is not an active customer of type `company`, or administration has not approved it |
| 404 | The label is not of one of your shipments |
| 422 `NO_APPLICABLE_RATE` | No rate takes a parcel of this weight and size |
