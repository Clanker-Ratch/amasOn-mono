# amaSón user manual

This manual explains how to use the amaSón web application as it is on the `dev` environment. There is one section for each kind of user: every employee, logistics, administration, heads of department, drivers and the public.

amaSón is a single web application. It works in any modern browser on a computer or a phone, and it can be installed as an app (a PWA). What you see depends on your account: the menu only shows the sections your permissions allow.

| Environment | Address |
|---|---|
| Test (`dev`) | <https://dev.amas0n.me> |
| Production | <https://amas0n.me> |

## Contents

1. [Getting started](#1-getting-started)
2. [Every employee: mail and documents](#2-every-employee-mail-and-documents)
3. [Logistics: shipments and the live map](#3-logistics-shipments-and-the-live-map)
4. [Administration: delivery notes and invoices](#4-administration-delivery-notes-and-invoices)
5. [The administrator: audit log](#5-the-administrator-audit-log)
6. [Drivers: today's route](#6-drivers-todays-route)
7. [Public pages](#7-public-pages)
8. [Not available yet](#8-not-available-yet)

## 1. Getting started

### Log in

1. Open the address of the environment.
2. Type your user name (the part of your address before the `@`, for example `ana`) and your password, and press **Log in**. Customers type their email instead.
3. You land on the **Home** page. The menu on the left lists the sections you can open. If one part of Home cannot be loaded (for example the invoices), the page still shows the rest and names the part that failed above the summaries.

If the email or the password is wrong, the page says so. After several failed attempts the account is locked for a while: wait and try again, or ask the administrator.

Your session stays open for the working day (8 hours). After that, or if the administrator deactivates your account, the application sends you back to the login page.

### Log out

Press **Log out** at the top right of any page. On a shared computer, always log out before you leave.

### Change your password

Press **Change password** (at the top of the management web, in **My account**, in **Today's route**, on the pickup point page or in the seller panel tabs). Write the current password and the new one, of at least 10 characters, twice.

### Install the app

On a phone, open the address in the browser and choose **Add to Home screen** (Android: browser menu; iPhone: Safari's share button). On a computer, use the install icon in the address bar. The installed app opens the same pages as the browser.

### What each user sees

| Section | Who sees it |
|---|---|
| Home, Mail, Documents | Every employee |
| Live map | Employees with the `tracking.view` permission (logistics and customer service) |
| Shipments | Employees with the `shipments.manage` permission (logistics) |
| Collaborators | The logistics manager, with the `logistics.collaborators.approve` permission |
| Delivery notes and invoices | Administration, with the `billing.issue` permission |
| Sellers | Administration, with the `marketplace.agreements.manage` permission |
| Audit log | The administrator only |
| Today's route | Drivers (at `/driver`) |

The administrator passes every permission check, so they see every section. The only exception is mail: nobody, not even the administrator, reads other people's mail.

## 2. Every employee: mail and documents

### Mail

Open **Mail** in the menu. The inbox lists your messages, newest first. Unread messages are in bold and carry a **New** badge. Open a message to read it: you see who sent it, who received it, when, and the text. Press **Reply** to answer: the recipient, the subject and the quoted message are already written, and outside addresses follow the same allowlist as any other email.

**Write to a colleague (internal mail)**

1. Press **New message**.
2. In **To**, start typing a colleague's first name or surname and pick them from the suggestions (or press **Enter** for the first one). You can also type a full address, such as `name@amason.com`, and press **Add**.
3. Write the **Subject** and the **Message**, and press **Send**.

Internal mail never leaves amaSón and has no limit on recipients.

**Write to someone outside (external mail)**

1. Press **New external email**.
2. Type the email and press **Add**.
3. Write the subject and the message, and press **Send**.

External mail goes out from your own company address: the name of your amaSón account at `amas0n.me` (for example `logistica@amas0n.me`), and replies come back to your inbox. You can write to collaborators (outside drivers, pickup points and sellers), to customers and to the domains and addresses the administrator allowed. If an address is none of those, nothing is sent, the page lists the addresses to check, and the attempt is written to the log. The same rule applies when you write from a mail program: the server refuses the address.

**Mail from outside.** Collaborators, customers and the allowed domains and addresses can write to any employee at `<name>@amas0n.me`, using the name of their amaSón account. The message appears in that person's inbox within seconds. Mail from anyone else is refused by the server, the sender gets an error back, and the refusal is written to the log. Mail to an address that does not belong to an active employee is not delivered. A message that the mail server could not verify still arrives, so be careful with messages that ask for money or passwords, even if they seem to come from a colleague.

**Use a mail program (Thunderbird, Outlook, a phone).** Your mailbox is on the company mail server, so any standard mail program can read it over IMAP and send over SMTP. Use your address on the mail server and the same password as in amaSón; when you change it here, the mail program needs the new one within a minute. In Thunderbird, choose **Account settings > Add mail account**, type your name, the address and the password, press **Configure manually** and enter:

| | Server | Port | Security | Authentication |
| --- | --- | --- | --- | --- |
| Incoming (IMAP) | `mail.amas0n.me` | 993 | SSL/TLS | Normal password |
| Outgoing (SMTP) | `mail.amas0n.me` | 465 | SSL/TLS | Normal password |

The user name is your full address on the mail server: `<name>@amas0n.me`, or `<name>@dev.amas0n.me` in the test environment. A deactivated account can no longer open its mail from a program.

### Documents

Open **Documents** in the menu. The left column shows the folders you are allowed to see. Pick a folder to list its files with their size, who uploaded them and when.

- **Download** a file with the button on its row. Every download is recorded in the audit log.
- **Upload** files by dragging them onto the box at the top, or with **Choose files**. You can upload several at once.
- **Delete** a file with the button on its row, and confirm.

A folder marked **View only** lets you read and download, but not upload or delete. Ask the head of your department if you need to edit a folder.

#### From an FTP client (FileZilla)

The same folders are on the FTP server, with the same permissions as in the web:

1. In FileZilla open **File > Site Manager > New site**.
2. Protocol **FTP**, host `dev.amas0n.me` (`amas0n.me` in production), port `21`, encryption **Require explicit FTP over TLS**.
3. Logon type **Normal**, your user name (the part of your email before the `@`) and your password of the web.

You see your private drive, the shared drives and a **Shared with me** folder. You can download from any of them, and upload, create folders, rename and delete where you can edit. Deleted files go to the trash. Files over 10 MiB are refused, and every action is recorded in the audit log.

To change the name of a file or of the open folder, choose **Rename** in its menu (**⋮**). It is offered where you can edit; a private drive itself keeps its name.

## 3. Logistics: shipments and the live map

### Shipments

Open **Shipments** in the menu. The table lists every shipment with its tracking code, customer, recipient, status and registration date. Use **Status** to show only the shipments in one status.

| Status | Meaning |
|---|---|
| Registered | Created, not paid yet |
| Paid | Paid, waiting to reach the warehouse |
| In the warehouse | In the warehouse, waiting for a route |
| Assigned to a van | On a confirmed route |
| Out for delivery | The driver started the route |
| Delivered | The driver scanned the QR code at the address |
| At a pickup point | Left at a pickup point for the customer to collect |
| Cancelled | Cancelled |
| Incident | The driver could not complete the stop |

**Register a shipment**

1. Press **New shipment**.
2. Pick the customer company, the type (parcel or letter), the weight and the size.
3. Fill in the sender, and choose if we collect the parcel at the sender's address or the sender drops it at a pickup point.
4. Fill in the recipient, and choose if we deliver the parcel to an address or to a pickup point. It cannot be the point where the parcel is dropped off. With a pickup point, the shipment keeps the point's address and not the recipient's own one.
5. Press **Register shipment**.
6. The shipment page opens with its tracking code. Press **Print label** and then **Print**, and stick the label on the parcel. The QR code on the label is the one the driver scans.

**See a shipment.** Press its tracking code in the table. The page shows its data and its status history: each change, when, who made it and where.

**Change the status of a shipment.** The buttons above the data only offer the changes possible now:

- **Mark as paid**, for a shipment registered by hand. Prepaid shipments and store orders are marked as paid when their payment arrives; the button only appears for an order's shipment if the order is already in logistics.
- **Receive in the warehouse**, for a paid shipment. Scanning its QR code in **Routes**, **Warehouse scan**, does the same and proposes its vehicle.
- **Flag an incident** and **Cancel shipment** ask you to confirm, with an optional comment for the history. They cannot be undone: a shipment with an incident can only be cancelled.

> For now this section shows sample shipments: it is not connected to the database yet.

### Live map

Open **Live map** to see where every vehicle is, on an OpenStreetMap map. The line above the map tells you the state of the connection:

- **Live · N vehicles**: positions are up to date.
- **Connection lost. Reconnecting…**: the map keeps the last positions, which may be out of date.
- **The tracking service rejected the session**: log out and log in again.

### Collaborators

Open **Collaborators** in the menu. **Pending applications** lists the customers who applied to be an outside driver or pickup point, oldest first. **Approve** admits them; **Reject** asks for a reason first. **Drivers** and **Pickup points** list the approved collaborators: **Revoke** withdraws one, also with a reason. Every decision goes to the audit log. The address, opening hours and capacity of a collaborator's pickup point are not shown yet: they wait for the database.

## 4. Administration: delivery notes and invoices

Open **Delivery notes and invoices**. Only the administration department and the administrator see this section.

1. Choose **Invoice** or **Delivery note** at the top.
2. Fill in the number (for example `F-2026-0001` or `A-2026-0001`) and the date. An invoice also has a due date and the VAT percentage.
3. Fill in the customer: name, tax ID and address. A delivery note can have a different delivery address.
4. Add one line per item with its description and quantity (and the unit price on an invoice). Use **Add line** and the ✕ button to add or remove lines. An invoice shows its taxable base, VAT and total as you type.
5. Add notes if needed and press **Create invoice PDF** or **Create delivery note PDF**.

The PDF downloads to your computer and is saved in **Documents**, in the **Invoices** or **Delivery notes** folder. Heads of department can read those folders, but only administration creates the documents. If you need the file again, press **Download again** or open the folder in Documents.

For a delivery note, write the tax ID and leave the field: if that customer has orders without a delivery note, **Order it delivers** lets you choose one.

### Sellers

Open **Sellers** to negotiate the sales agreements of the marketplace sellers. The list starts with the pending negotiations; change **Status** to see the agreed, suspended, rejected or terminated ones, or all of them. **In force** says whether the seller can sell today.

1. To start a negotiation, press **New negotiation**, enter the seller number and amaSón's first proposal (commission, payout day and start date) and press **Open negotiation**.
2. Open an agreement to see every proposal. Record the seller's counter-proposal, or a new one from amaSón, with **Add proposal**.
3. To accept the last proposal, upload the signed contract to **Documents**, enter its document number and press **Agree**.
4. **Reject** a negotiation, or **Suspend** or **Terminate** an agreement, always with a reason. Suspending or terminating an agreement stops the seller's sales at once.

## 5. The administrator: audit log

Open **Audit log**. It lists, newest first, the completed actions (create, update, delete, download, login...), the processes started and abandoned, and the failed procedures of every block: date, user, action, block or entity (such as `shipments` or `document`), the record affected and, for processes and errors, the name of the process. Failed procedures are highlighted. Only the administrator reads it.

- **Filter** by block or entity, by action and by a range of dates, and press **Search**. **Clear** removes the filters.
- Press a user's email to see only that person's activity, and **Show everyone** to go back.
- **Load more** shows older entries.
- **Export PDF** downloads the entries that match the filters (up to 5,000; narrow the filters if there are more).

### Mail allowlist

Open **Administration > Mail allowlist** to decide which outside domains and addresses the company may exchange mail with. Type a whole domain (`partner.com`) or one address (`ana@partner.com`) and press **Add**: from then on employees can write to it, and its mail reaches their inbox. Press **Remove** to close it again. Collaborators and customers need no entry, and mail inside the company is always allowed. Every change, and every message refused because of the list, is in the audit log.

## 6. Drivers: today's route

Drivers open **/driver** (the installed app opens it directly) and log in with their account. The page shows the vehicle and the stops of today's route in order. Allow the browser to use the camera and the location when it asks: the camera reads the QR codes and the location shows your van on the live map.

**Before leaving: load check**

1. While you load the van, press **Scan parcel** and scan the QR code of each parcel. The page counts the parcels on board.
2. When every parcel is scanned, press **Start route**.

**At each stop**

The current stop is highlighted; the others are locked until you finish it. If the stop has a phone number, you can call it from the page.

- **Delivery or drop-off at a pickup point:** press **Scan parcel** and scan the parcel's QR code. A delivery is only closed by scanning the right code; the page warns you if you scan the parcel of another stop.
- **Stop without a parcel of its own** (such as a return pickup): press the confirm button and confirm.
- **If you cannot complete the stop**, press **Can't complete this stop** and choose the reason: nobody was there, wrong address or the customer refused. The shipment goes to the Incident status.

When there are no stops left, the route is finished. If no route appears, the manager has not confirmed it yet: press **Check again** later.

## Pickup point staff

Sign in with the account of the pickup point. Open **Handover** to scan the parcel's QR and confirm its handover to the recipient. For a customer dropping off a prepaid parcel, open **Receive prepaid parcel** instead.

1. Scan the drop-off QR from the customer's receipt or enter its code. Measure the parcel and enter its weight in grams and its length, width and height in centimetres.
2. Press **Check measurements**. If the price changes, show the customer the recalculated total and select **Customer accepts** or **Customer declines**. The app asks again if the tariff has changed since that quote.
3. After the parcel is received, open the Redsys payment link if there is an additional amount, or tell the customer the refund amount shown. Press **Print label** to print the address and QR for logistics.

## 7. Public pages

These pages need no account.

- **Pickup points** (`/pickup-points`): a map with every pickup point and its opening hours, to collect a parcel. For now it shows sample points.

### My account

Log in with your customer account to see **My account** (`/account`):

- **My orders**: every order with its date, total and state. Web orders have a **Receipt**, and **Track** follows the parcel.
- **My shipments**: the parcels you sent.
- **My invoices**: download the PDF of your invoices. Phone and email orders are billed this way. An invoice written by hand by the office does not appear here: ask for it.
- **My details**: change your name, phone and delivery address. To change the email or the tax ID, contact amaSón.

### Become a collaborator

Log in with your customer account and open **Become a collaborator** from **My account** (`/collaborate`). Choose **Driver** or **Pickup point** and press **Apply**. The first time, the page also asks for your details or those of your company: the tax ID and the legal name are required. Logistics reviews each application. **My applications** shows every application with its status (pending review, approved, rejected or revoked) and the reason of a rejection or a revocation. You cannot apply again for a service that is pending or approved; after a rejection or a revocation you can. Seller applications go to administration; if the service is temporarily unavailable the page says so, and you can try again later. When you are already a collaborator, the page shows your saved details instead of asking again: tick **These details are correct** to send the application. To change them, contact amaSón.

### Users

Open **Users** to create and edit accounts. Press **New user** and choose the type:

- **Employee**: needs a department. When you press **Create user**, the form stays open on the new employee so you can tick their roles at once.
- **Company driver**: create an employee in the logistics department and tick a role that holds the driver permission (`routes.drive`). At the next login they open **Today's route**.
- **Collaborator**: the form also asks whether it is a person or a company, the tax ID and the legal name (empty means the user's name). The collaborator record is created with the account, so it appears in the collaborators lists.
- **Admin** and **Customer**: only the basic details and a password.

## 8. Not available yet

These parts of the product are planned but not finished on `dev`. Their menu entries, where they exist, say "This section is not built yet".

- Fleet (vehicles).
- Shipments and pickup points from the database (the screens show sample data).
- The public store, sending a parcel without an account and its tracking page.
- The seller's products and payouts.
- Mail attachments, and mail kept after a server restart.
