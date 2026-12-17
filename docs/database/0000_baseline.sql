-- =====================================================================
-- amasOn: baseline of the database (#231)
--
-- The structure of the shared database on December 17, 2026, before the
-- numbered scripts 0001 and later: 60 tables, 17 views and 26 triggers, all
-- with the dev_ prefix. It has no rows.
--
-- It rebuilds the structure from nothing: run it in an EMPTY database (select
-- it first, or uncomment USE), then the numbered scripts in order. Do NOT run
-- it on the shared database, which already has all of this. It has no DROP
-- TABLE: with "stop on error" on, there it stops at the first table and
-- changes nothing.
--
-- Do not edit it when the schema changes: write a new numbered script. It is
-- the output of this command, without the DEFINER clauses, the AUTO_INCREMENT
-- counters and the names of the server and the database:
--
--   mysqldump --no-data --routines --triggers --skip-add-drop-table <database>
--
-- It needs MariaDB 10.10 or later, for the utf8mb4_uca1400_ai_ci collation.
-- Rollback: drop the database it was run in.
-- =====================================================================

-- USE your_database;

/*!40101 SET @OLD_CHARACTER_SET_CLIENT=@@CHARACTER_SET_CLIENT */;
/*!40101 SET @OLD_CHARACTER_SET_RESULTS=@@CHARACTER_SET_RESULTS */;
/*!40101 SET @OLD_COLLATION_CONNECTION=@@COLLATION_CONNECTION */;
/*!40101 SET NAMES utf8mb4 */;
/*!40103 SET @OLD_TIME_ZONE=@@TIME_ZONE */;
/*!40103 SET TIME_ZONE='+00:00' */;
/*!40014 SET @OLD_UNIQUE_CHECKS=@@UNIQUE_CHECKS, UNIQUE_CHECKS=0 */;
/*!40014 SET @OLD_FOREIGN_KEY_CHECKS=@@FOREIGN_KEY_CHECKS, FOREIGN_KEY_CHECKS=0 */;
/*!40101 SET @OLD_SQL_MODE=@@SQL_MODE, SQL_MODE='NO_AUTO_VALUE_ON_ZERO' */;
/*!40111 SET @OLD_SQL_NOTES=@@SQL_NOTES, SQL_NOTES=0 */;

--
-- Table structure for table `dev_alert`
--

/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `dev_alert` (
  `id` bigint(20) NOT NULL AUTO_INCREMENT,
  `type` enum('low_stock','non_payment','pending_invoice','route_deviation','invalid_id','delivery_cancellation','pending_return','data_modified','vehicle_breakdown','vehicle_stopped','vehicle_service_due','logistics_application','sales_negotiation') NOT NULL,
  `entity` varchar(50) NOT NULL,
  `entity_id` bigint(20) NOT NULL,
  `message` varchar(255) NOT NULL,
  `department_id` int(11) DEFAULT NULL,
  `user_id` int(11) DEFAULT NULL,
  `is_read` tinyint(1) NOT NULL DEFAULT 0,
  `created_at` datetime NOT NULL DEFAULT current_timestamp(),
  PRIMARY KEY (`id`),
  KEY `dev_idx_alert_department_unread` (`department_id`,`is_read`),
  KEY `dev_idx_alert_user_unread` (`user_id`,`is_read`),
  CONSTRAINT `dev_fk_alert_department_id` FOREIGN KEY (`department_id`) REFERENCES `dev_department` (`id`) ON DELETE SET NULL,
  CONSTRAINT `dev_fk_alert_user_id` FOREIGN KEY (`user_id`) REFERENCES `dev_app_user` (`id`) ON DELETE SET NULL
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Table structure for table `dev_app_user`
--

/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `dev_app_user` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `email` varchar(150) NOT NULL,
  `password_hash` varchar(255) NOT NULL,
  `name` varchar(80) NOT NULL,
  `last_name` varchar(120) DEFAULT NULL,
  `phone` varchar(20) DEFAULT NULL,
  `type` enum('admin','employee','collaborator','customer','service') NOT NULL,
  `department_id` int(11) DEFAULT NULL,
  `is_department_head` tinyint(1) NOT NULL DEFAULT 0,
  `active` tinyint(1) NOT NULL DEFAULT 1,
  `failed_attempts` tinyint(4) NOT NULL DEFAULT 0,
  `locked_until` datetime DEFAULT NULL,
  `created_at` datetime NOT NULL DEFAULT current_timestamp(),
  `updated_at` datetime NOT NULL DEFAULT current_timestamp() ON UPDATE current_timestamp(),
  PRIMARY KEY (`id`),
  UNIQUE KEY `dev_uq_app_user_email` (`email`),
  KEY `dev_fk_app_user_department_id` (`department_id`),
  CONSTRAINT `dev_fk_app_user_department_id` FOREIGN KEY (`department_id`) REFERENCES `dev_department` (`id`) ON DELETE SET NULL
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Table structure for table `dev_audit_log`
--

/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `dev_audit_log` (
  `id` bigint(20) NOT NULL AUTO_INCREMENT,
  `user_id` int(11) DEFAULT NULL,
  `action` enum('create','update','delete','read','login','login_failed','download') NOT NULL,
  `entity` varchar(50) NOT NULL,
  `entity_id` bigint(20) DEFAULT NULL,
  `ip` varchar(45) DEFAULT NULL,
  `data_before` longtext CHARACTER SET utf8mb4 COLLATE utf8mb4_bin DEFAULT NULL CHECK (json_valid(`data_before`)),
  `data_after` longtext CHARACTER SET utf8mb4 COLLATE utf8mb4_bin DEFAULT NULL CHECK (json_valid(`data_after`)),
  `occurred_at` datetime(3) NOT NULL DEFAULT current_timestamp(3),
  PRIMARY KEY (`id`),
  KEY `dev_idx_audit_log_user_time` (`user_id`,`occurred_at`),
  KEY `dev_idx_audit_log_entity` (`entity`,`entity_id`),
  CONSTRAINT `dev_fk_audit_log_user_id` FOREIGN KEY (`user_id`) REFERENCES `dev_app_user` (`id`) ON DELETE SET NULL
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Table structure for table `dev_collaborator`
--

/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `dev_collaborator` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `type` enum('individual','company') NOT NULL,
  `tax_id` varchar(15) NOT NULL,
  `legal_name` varchar(150) NOT NULL,
  `trade_name` varchar(150) DEFAULT NULL,
  `email` varchar(150) DEFAULT NULL,
  `phone` varchar(20) DEFAULT NULL,
  `address` varchar(200) DEFAULT NULL,
  `postal_code` char(5) DEFAULT NULL,
  `city` varchar(80) DEFAULT NULL,
  `iban` varchar(34) DEFAULT NULL,
  `user_id` int(11) DEFAULT NULL,
  `active` tinyint(1) NOT NULL DEFAULT 1,
  `created_at` datetime NOT NULL DEFAULT current_timestamp(),
  `updated_at` datetime NOT NULL DEFAULT current_timestamp() ON UPDATE current_timestamp(),
  `row_version` int(11) NOT NULL DEFAULT 0,
  PRIMARY KEY (`id`),
  UNIQUE KEY `dev_uq_collaborator_tax_id` (`tax_id`),
  UNIQUE KEY `dev_uq_collaborator_user_id` (`user_id`),
  KEY `dev_idx_collaborator_legal_name` (`legal_name`),
  CONSTRAINT `dev_fk_collaborator_user_id` FOREIGN KEY (`user_id`) REFERENCES `dev_app_user` (`id`) ON DELETE SET NULL,
  CONSTRAINT `dev_collaborator_chk1` CHECK (`iban` is null or char_length(`iban`) between 15 and 34)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Table structure for table `dev_commission`
--

/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `dev_commission` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `pickup_point_id` int(11) NOT NULL,
  `shipment_id` int(11) NOT NULL,
  `amount_cents` int(11) NOT NULL,
  `settled` tinyint(1) NOT NULL DEFAULT 0,
  `commission_date` date NOT NULL,
  PRIMARY KEY (`id`),
  UNIQUE KEY `dev_uq_commission_shipment_point` (`shipment_id`,`pickup_point_id`),
  KEY `dev_fk_commission_pickup_point_id` (`pickup_point_id`),
  CONSTRAINT `dev_fk_commission_pickup_point_id` FOREIGN KEY (`pickup_point_id`) REFERENCES `dev_pickup_point` (`id`),
  CONSTRAINT `dev_fk_commission_shipment_id` FOREIGN KEY (`shipment_id`) REFERENCES `dev_shipment` (`id`),
  CONSTRAINT `dev_commission_chk1` CHECK (`amount_cents` >= 0)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Table structure for table `dev_complaint`
--

/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `dev_complaint` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `customer_id` int(11) NOT NULL,
  `shipment_id` int(11) DEFAULT NULL,
  `order_id` int(11) DEFAULT NULL,
  `channel` enum('phone','email') NOT NULL,
  `description` text NOT NULL,
  `status` enum('open','in_progress','resolved','rejected') NOT NULL DEFAULT 'open',
  `document_id` int(11) DEFAULT NULL,
  `handled_by` int(11) NOT NULL,
  `created_at` datetime NOT NULL DEFAULT current_timestamp(),
  `closed_at` datetime DEFAULT NULL,
  `row_version` int(11) NOT NULL DEFAULT 0,
  PRIMARY KEY (`id`),
  KEY `dev_fk_complaint_customer_id` (`customer_id`),
  KEY `dev_fk_complaint_document_id` (`document_id`),
  KEY `dev_fk_complaint_handled_by` (`handled_by`),
  KEY `dev_fk_complaint_shipment_customer` (`shipment_id`,`customer_id`),
  KEY `dev_fk_complaint_order_customer` (`order_id`,`customer_id`),
  CONSTRAINT `dev_fk_complaint_customer_id` FOREIGN KEY (`customer_id`) REFERENCES `dev_customer` (`id`),
  CONSTRAINT `dev_fk_complaint_document_id` FOREIGN KEY (`document_id`) REFERENCES `dev_document` (`id`) ON DELETE SET NULL,
  CONSTRAINT `dev_fk_complaint_handled_by` FOREIGN KEY (`handled_by`) REFERENCES `dev_app_user` (`id`),
  CONSTRAINT `dev_fk_complaint_order_customer` FOREIGN KEY (`order_id`, `customer_id`) REFERENCES `dev_customer_order` (`id`, `customer_id`),
  CONSTRAINT `dev_fk_complaint_shipment_customer` FOREIGN KEY (`shipment_id`, `customer_id`) REFERENCES `dev_shipment` (`id`, `customer_id`),
  CONSTRAINT `dev_complaint_chk1` CHECK (`shipment_id` is null or `order_id` is null),
  CONSTRAINT `dev_complaint_chk2` CHECK (`status` in ('resolved','rejected') = (`closed_at` is not null))
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Table structure for table `dev_customer`
--

/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `dev_customer` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `type` enum('individual','company') NOT NULL,
  `tax_id` varchar(15) NOT NULL,
  `name` varchar(150) NOT NULL,
  `email` varchar(150) DEFAULT NULL,
  `phone` varchar(20) DEFAULT NULL,
  `address` varchar(200) DEFAULT NULL,
  `postal_code` char(5) DEFAULT NULL,
  `city` varchar(80) DEFAULT NULL,
  `latitude` decimal(9,6) DEFAULT NULL,
  `longitude` decimal(9,6) DEFAULT NULL,
  `billing_mode` enum('immediate','fixed_date') NOT NULL DEFAULT 'immediate',
  `billing_day` tinyint(4) DEFAULT NULL,
  `max_installments` tinyint(4) NOT NULL DEFAULT 1,
  `user_id` int(11) DEFAULT NULL,
  `active` tinyint(1) NOT NULL DEFAULT 1,
  `created_at` datetime NOT NULL DEFAULT current_timestamp(),
  `updated_at` datetime NOT NULL DEFAULT current_timestamp() ON UPDATE current_timestamp(),
  `row_version` int(11) NOT NULL DEFAULT 0,
  PRIMARY KEY (`id`),
  UNIQUE KEY `dev_uq_customer_tax_id` (`tax_id`),
  UNIQUE KEY `dev_uq_customer_user_id` (`user_id`),
  KEY `dev_idx_customer_name` (`name`),
  CONSTRAINT `dev_fk_customer_user_id` FOREIGN KEY (`user_id`) REFERENCES `dev_app_user` (`id`) ON DELETE SET NULL,
  CONSTRAINT `dev_customer_chk1` CHECK (`billing_day` is null or `billing_day` between 1 and 31),
  CONSTRAINT `dev_customer_chk2` CHECK (`max_installments` between 1 and 3),
  CONSTRAINT `dev_customer_chk3` CHECK (`billing_mode` = 'fixed_date' = (`billing_day` is not null)),
  CONSTRAINT `dev_customer_chk4` CHECK (`latitude` is null = (`longitude` is null) and (`latitude` is null or `latitude` between -90 and 90 and `longitude` between -180 and 180)),
  CONSTRAINT `dev_customer_chk5` CHECK (`postal_code` is null or `postal_code` regexp '^[0-9]{5}$')
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Table structure for table `dev_customer_order`
--

/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `dev_customer_order` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `number` varchar(20) NOT NULL,
  `customer_id` int(11) NOT NULL,
  `order_date` date NOT NULL,
  `channel` enum('phone','email','web') NOT NULL,
  `status` enum('registered','in_logistics','delivered','cancelled','returned') NOT NULL DEFAULT 'registered',
  `handled_by` int(11) DEFAULT NULL,
  `notes` varchar(500) DEFAULT NULL,
  `created_at` datetime NOT NULL DEFAULT current_timestamp(),
  `updated_at` datetime NOT NULL DEFAULT current_timestamp() ON UPDATE current_timestamp(),
  `row_version` int(11) NOT NULL DEFAULT 0,
  PRIMARY KEY (`id`),
  UNIQUE KEY `dev_uq_customer_order_number` (`number`),
  UNIQUE KEY `dev_uq_customer_order_id_customer` (`id`,`customer_id`),
  KEY `dev_fk_customer_order_customer_id` (`customer_id`),
  KEY `dev_fk_customer_order_handled_by` (`handled_by`),
  CONSTRAINT `dev_fk_customer_order_customer_id` FOREIGN KEY (`customer_id`) REFERENCES `dev_customer` (`id`),
  CONSTRAINT `dev_fk_customer_order_handled_by` FOREIGN KEY (`handled_by`) REFERENCES `dev_app_user` (`id`),
  CONSTRAINT `dev_customer_order_chk1` CHECK (`channel` = 'web' or `handled_by` is not null)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
/*!40101 SET character_set_client = @saved_cs_client */;
/*!50003 SET @saved_cs_client      = @@character_set_client */ ;
/*!50003 SET @saved_cs_results     = @@character_set_results */ ;
/*!50003 SET @saved_col_connection = @@collation_connection */ ;
/*!50003 SET character_set_client  = utf8mb4 */ ;
/*!50003 SET character_set_results = utf8mb4 */ ;
/*!50003 SET collation_connection  = utf8mb4_uca1400_ai_ci */ ;
/*!50003 SET @saved_sql_mode       = @@sql_mode */ ;
/*!50003 SET sql_mode              = 'STRICT_TRANS_TABLES,ERROR_FOR_DIVISION_BY_ZERO,NO_AUTO_CREATE_USER,NO_ENGINE_SUBSTITUTION' */ ;
DELIMITER ;;
/*!50003 CREATE*/ /*!50003 TRIGGER dev_trg_customer_order_customer_update BEFORE UPDATE ON dev_customer_order
FOR EACH ROW
BEGIN
  IF NEW.customer_id <> OLD.customer_id
     AND EXISTS (SELECT 1 FROM dev_delivery_note WHERE order_id = OLD.id LOCK IN SHARE MODE) THEN
    SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT = 'The customer of an order with a delivery note cannot change';
  END IF;
END
*/;;
DELIMITER ;
/*!50003 SET sql_mode              = @saved_sql_mode */ ;
/*!50003 SET character_set_client  = @saved_cs_client */ ;
/*!50003 SET character_set_results = @saved_cs_results */ ;
/*!50003 SET collation_connection  = @saved_col_connection */ ;

--
-- Table structure for table `dev_delivery`
--

/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `dev_delivery` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `shipment_id` int(11) NOT NULL,
  `driver_id` int(11) DEFAULT NULL,
  `pickup_point_id` int(11) DEFAULT NULL,
  `receiver_name` varchar(150) NOT NULL,
  `receiver_id_number` varchar(9) NOT NULL,
  `id_number_valid` tinyint(1) GENERATED ALWAYS AS (`receiver_id_number` regexp '^[0-9XYZ][0-9]{7}[A-Z]$' and substr('TRWAGMYFPDXBNJZSQVHLCKE',cast(concat(case left(`receiver_id_number`,1) when 'X' then '0' when 'Y' then '1' when 'Z' then '2' else left(`receiver_id_number`,1) end,substr(`receiver_id_number`,2,7)) as unsigned) MOD 23 + 1,1) = right(`receiver_id_number`,1)) VIRTUAL,
  `signature_path` varchar(255) NOT NULL,
  `pin_verified` tinyint(1) DEFAULT NULL,
  PRIMARY KEY (`id`),
  UNIQUE KEY `dev_uq_delivery_shipment_id` (`shipment_id`),
  KEY `dev_fk_delivery_driver_id` (`driver_id`),
  KEY `dev_fk_delivery_pickup_point_id` (`pickup_point_id`),
  CONSTRAINT `dev_fk_delivery_driver_id` FOREIGN KEY (`driver_id`) REFERENCES `dev_driver` (`id`),
  CONSTRAINT `dev_fk_delivery_pickup_point_id` FOREIGN KEY (`pickup_point_id`) REFERENCES `dev_pickup_point` (`id`),
  CONSTRAINT `dev_fk_delivery_shipment_id` FOREIGN KEY (`shipment_id`) REFERENCES `dev_shipment` (`id`),
  CONSTRAINT `dev_delivery_chk1` CHECK (`driver_id` is null <> (`pickup_point_id` is null))
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
/*!40101 SET character_set_client = @saved_cs_client */;
/*!50003 SET @saved_cs_client      = @@character_set_client */ ;
/*!50003 SET @saved_cs_results     = @@character_set_results */ ;
/*!50003 SET @saved_col_connection = @@collation_connection */ ;
/*!50003 SET character_set_client  = utf8mb4 */ ;
/*!50003 SET character_set_results = utf8mb4 */ ;
/*!50003 SET collation_connection  = utf8mb4_uca1400_ai_ci */ ;
/*!50003 SET @saved_sql_mode       = @@sql_mode */ ;
/*!50003 SET sql_mode              = 'STRICT_TRANS_TABLES,ERROR_FOR_DIVISION_BY_ZERO,NO_AUTO_CREATE_USER,NO_ENGINE_SUBSTITUTION' */ ;
DELIMITER ;;
/*!50003 CREATE*/ /*!50003 TRIGGER dev_trg_delivery_pin_insert BEFORE INSERT ON dev_delivery
FOR EACH ROW
BEGIN
  IF NOT (NEW.pin_verified <=> 1)
     AND (SELECT pin_hash FROM dev_shipment WHERE id = NEW.shipment_id) IS NOT NULL THEN
    SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT = 'This shipment needs its PIN to be delivered';
  END IF;
END
*/;;
DELIMITER ;
/*!50003 SET sql_mode              = @saved_sql_mode */ ;
/*!50003 SET character_set_client  = @saved_cs_client */ ;
/*!50003 SET character_set_results = @saved_cs_results */ ;
/*!50003 SET collation_connection  = @saved_col_connection */ ;

--
-- Table structure for table `dev_delivery_note`
--

/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `dev_delivery_note` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `number` varchar(20) NOT NULL,
  `order_id` int(11) NOT NULL,
  `invoice_id` int(11) DEFAULT NULL,
  `delivery_date` date DEFAULT NULL,
  `created_at` datetime NOT NULL DEFAULT current_timestamp(),
  PRIMARY KEY (`id`),
  UNIQUE KEY `dev_uq_delivery_note_number` (`number`),
  UNIQUE KEY `dev_uq_delivery_note_order_id` (`order_id`),
  KEY `dev_fk_delivery_note_invoice_id` (`invoice_id`),
  CONSTRAINT `dev_fk_delivery_note_invoice_id` FOREIGN KEY (`invoice_id`) REFERENCES `dev_invoice` (`id`) ON DELETE SET NULL,
  CONSTRAINT `dev_fk_delivery_note_order_id` FOREIGN KEY (`order_id`) REFERENCES `dev_customer_order` (`id`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
/*!40101 SET character_set_client = @saved_cs_client */;
/*!50003 SET @saved_cs_client      = @@character_set_client */ ;
/*!50003 SET @saved_cs_results     = @@character_set_results */ ;
/*!50003 SET @saved_col_connection = @@collation_connection */ ;
/*!50003 SET character_set_client  = utf8mb4 */ ;
/*!50003 SET character_set_results = utf8mb4 */ ;
/*!50003 SET collation_connection  = utf8mb4_uca1400_ai_ci */ ;
/*!50003 SET @saved_sql_mode       = @@sql_mode */ ;
/*!50003 SET sql_mode              = 'STRICT_TRANS_TABLES,ERROR_FOR_DIVISION_BY_ZERO,NO_AUTO_CREATE_USER,NO_ENGINE_SUBSTITUTION' */ ;
DELIMITER ;;
/*!50003 CREATE*/ /*!50003 TRIGGER dev_trg_delivery_note_customer_insert BEFORE INSERT ON dev_delivery_note
FOR EACH ROW
BEGIN
  DECLARE v_customer INT;
  IF NEW.invoice_id IS NOT NULL THEN
    SELECT customer_id INTO v_customer FROM dev_customer_order WHERE id = NEW.order_id LOCK IN SHARE MODE;
    IF v_customer <> (SELECT customer_id FROM dev_invoice WHERE id = NEW.invoice_id) THEN
      SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT = 'The invoice and the order belong to different customers';
    END IF;
  END IF;
END
*/;;
DELIMITER ;
/*!50003 SET sql_mode              = @saved_sql_mode */ ;
/*!50003 SET character_set_client  = @saved_cs_client */ ;
/*!50003 SET character_set_results = @saved_cs_results */ ;
/*!50003 SET collation_connection  = @saved_col_connection */ ;
/*!50003 SET @saved_cs_client      = @@character_set_client */ ;
/*!50003 SET @saved_cs_results     = @@character_set_results */ ;
/*!50003 SET @saved_col_connection = @@collation_connection */ ;
/*!50003 SET character_set_client  = utf8mb4 */ ;
/*!50003 SET character_set_results = utf8mb4 */ ;
/*!50003 SET collation_connection  = utf8mb4_uca1400_ai_ci */ ;
/*!50003 SET @saved_sql_mode       = @@sql_mode */ ;
/*!50003 SET sql_mode              = 'STRICT_TRANS_TABLES,ERROR_FOR_DIVISION_BY_ZERO,NO_AUTO_CREATE_USER,NO_ENGINE_SUBSTITUTION' */ ;
DELIMITER ;;
/*!50003 CREATE*/ /*!50003 TRIGGER dev_trg_delivery_note_customer_update BEFORE UPDATE ON dev_delivery_note
FOR EACH ROW
BEGIN
  DECLARE v_customer INT;
  IF NEW.invoice_id IS NOT NULL THEN
    SELECT customer_id INTO v_customer FROM dev_customer_order WHERE id = NEW.order_id LOCK IN SHARE MODE;
    IF v_customer <> (SELECT customer_id FROM dev_invoice WHERE id = NEW.invoice_id) THEN
      SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT = 'The invoice and the order belong to different customers';
    END IF;
  END IF;
END
*/;;
DELIMITER ;
/*!50003 SET sql_mode              = @saved_sql_mode */ ;
/*!50003 SET character_set_client  = @saved_cs_client */ ;
/*!50003 SET character_set_results = @saved_cs_results */ ;
/*!50003 SET collation_connection  = @saved_col_connection */ ;

--
-- Table structure for table `dev_department`
--

/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `dev_department` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `name` varchar(50) NOT NULL,
  `description` varchar(255) DEFAULT NULL,
  PRIMARY KEY (`id`),
  UNIQUE KEY `dev_uq_department_name` (`name`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Table structure for table `dev_document`
--

/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `dev_document` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `folder_id` int(11) NOT NULL,
  `name` varchar(255) NOT NULL,
  `file_path` varchar(255) NOT NULL,
  `mime_type` varchar(100) NOT NULL,
  `size_bytes` bigint(20) NOT NULL,
  `owner_id` int(11) NOT NULL,
  `order_id` int(11) DEFAULT NULL,
  `shipment_id` int(11) DEFAULT NULL,
  `active` tinyint(1) NOT NULL DEFAULT 1,
  `created_at` datetime NOT NULL DEFAULT current_timestamp(),
  `updated_at` datetime NOT NULL DEFAULT current_timestamp() ON UPDATE current_timestamp(),
  PRIMARY KEY (`id`),
  KEY `dev_fk_document_folder_id` (`folder_id`),
  KEY `dev_fk_document_owner_id` (`owner_id`),
  KEY `dev_fk_document_order_id` (`order_id`),
  KEY `dev_fk_document_shipment_id` (`shipment_id`),
  CONSTRAINT `dev_fk_document_folder_id` FOREIGN KEY (`folder_id`) REFERENCES `dev_folder` (`id`),
  CONSTRAINT `dev_fk_document_order_id` FOREIGN KEY (`order_id`) REFERENCES `dev_customer_order` (`id`) ON DELETE SET NULL,
  CONSTRAINT `dev_fk_document_owner_id` FOREIGN KEY (`owner_id`) REFERENCES `dev_app_user` (`id`),
  CONSTRAINT `dev_fk_document_shipment_id` FOREIGN KEY (`shipment_id`) REFERENCES `dev_shipment` (`id`) ON DELETE SET NULL
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Table structure for table `dev_driver`
--

/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `dev_driver` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `user_id` int(11) NOT NULL,
  `available` tinyint(1) NOT NULL DEFAULT 1,
  `unavailable_reason` varchar(100) DEFAULT NULL,
  `row_version` int(11) NOT NULL DEFAULT 0,
  PRIMARY KEY (`id`),
  UNIQUE KEY `dev_uq_driver_user_id` (`user_id`),
  CONSTRAINT `dev_fk_driver_user_id` FOREIGN KEY (`user_id`) REFERENCES `dev_app_user` (`id`),
  CONSTRAINT `dev_driver_chk1` CHECK (`available` = 0 or `unavailable_reason` is null)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Table structure for table `dev_driver_license`
--

/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `dev_driver_license` (
  `driver_id` int(11) NOT NULL,
  `license` enum('A','B','C') NOT NULL,
  PRIMARY KEY (`driver_id`,`license`),
  CONSTRAINT `dev_fk_driver_license_driver_id` FOREIGN KEY (`driver_id`) REFERENCES `dev_driver` (`id`) ON DELETE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Table structure for table `dev_event`
--

/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `dev_event` (
  `id` bigint(20) NOT NULL AUTO_INCREMENT,
  `type` varchar(64) NOT NULL,
  `data` longtext CHARACTER SET utf8mb4 COLLATE utf8mb4_bin NOT NULL CHECK (json_valid(`data`)),
  `actor` varchar(150) DEFAULT NULL,
  `occurred_at` datetime(3) NOT NULL,
  PRIMARY KEY (`id`),
  KEY `dev_idx_event_type_time` (`type`,`occurred_at`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Table structure for table `dev_folder`
--

/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `dev_folder` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `name` varchar(150) NOT NULL,
  `parent_folder_id` int(11) DEFAULT NULL,
  `department_id` int(11) DEFAULT NULL,
  `customer_id` int(11) DEFAULT NULL,
  `owner_id` int(11) NOT NULL,
  `created_at` datetime NOT NULL DEFAULT current_timestamp(),
  `parent_key` int(11) GENERATED ALWAYS AS (ifnull(`parent_folder_id`,0)) VIRTUAL,
  PRIMARY KEY (`id`),
  UNIQUE KEY `dev_uq_folder_parent_name` (`parent_folder_id`,`name`),
  UNIQUE KEY `dev_uq_folder_name` (`parent_key`,`name`),
  KEY `dev_fk_folder_department_id` (`department_id`),
  KEY `dev_fk_folder_customer_id` (`customer_id`),
  KEY `dev_fk_folder_owner_id` (`owner_id`),
  CONSTRAINT `dev_fk_folder_customer_id` FOREIGN KEY (`customer_id`) REFERENCES `dev_customer` (`id`) ON DELETE SET NULL,
  CONSTRAINT `dev_fk_folder_department_id` FOREIGN KEY (`department_id`) REFERENCES `dev_department` (`id`) ON DELETE SET NULL,
  CONSTRAINT `dev_fk_folder_owner_id` FOREIGN KEY (`owner_id`) REFERENCES `dev_app_user` (`id`),
  CONSTRAINT `dev_fk_folder_parent_folder_id` FOREIGN KEY (`parent_folder_id`) REFERENCES `dev_folder` (`id`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
/*!40101 SET character_set_client = @saved_cs_client */;
/*!50003 SET @saved_cs_client      = @@character_set_client */ ;
/*!50003 SET @saved_cs_results     = @@character_set_results */ ;
/*!50003 SET @saved_col_connection = @@collation_connection */ ;
/*!50003 SET character_set_client  = utf8mb4 */ ;
/*!50003 SET character_set_results = utf8mb4 */ ;
/*!50003 SET collation_connection  = utf8mb4_uca1400_ai_ci */ ;
/*!50003 SET @saved_sql_mode       = @@sql_mode */ ;
/*!50003 SET sql_mode              = 'STRICT_TRANS_TABLES,ERROR_FOR_DIVISION_BY_ZERO,NO_AUTO_CREATE_USER,NO_ENGINE_SUBSTITUTION' */ ;
DELIMITER ;;
/*!50003 CREATE*/ /*!50003 TRIGGER dev_trg_folder_parent_insert BEFORE INSERT ON dev_folder
FOR EACH ROW
BEGIN
  DECLARE v_department INT;
  IF NEW.parent_folder_id IS NOT NULL THEN
    SELECT department_id INTO v_department FROM dev_folder WHERE id = NEW.parent_folder_id LOCK IN SHARE MODE;
    IF NOT (v_department <=> NEW.department_id) THEN
      SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT = 'A subfolder has the department of its parent';
    END IF;
  END IF;
END
*/;;
DELIMITER ;
/*!50003 SET sql_mode              = @saved_sql_mode */ ;
/*!50003 SET character_set_client  = @saved_cs_client */ ;
/*!50003 SET character_set_results = @saved_cs_results */ ;
/*!50003 SET collation_connection  = @saved_col_connection */ ;
/*!50003 SET @saved_cs_client      = @@character_set_client */ ;
/*!50003 SET @saved_cs_results     = @@character_set_results */ ;
/*!50003 SET @saved_col_connection = @@collation_connection */ ;
/*!50003 SET character_set_client  = utf8mb4 */ ;
/*!50003 SET character_set_results = utf8mb4 */ ;
/*!50003 SET collation_connection  = utf8mb4_uca1400_ai_ci */ ;
/*!50003 SET @saved_sql_mode       = @@sql_mode */ ;
/*!50003 SET sql_mode              = 'STRICT_TRANS_TABLES,ERROR_FOR_DIVISION_BY_ZERO,NO_AUTO_CREATE_USER,NO_ENGINE_SUBSTITUTION' */ ;
DELIMITER ;;
/*!50003 CREATE*/ /*!50003 TRIGGER dev_trg_folder_parent_update BEFORE UPDATE ON dev_folder
FOR EACH ROW
BEGIN
  DECLARE v_department INT;
  DECLARE v_ancestor INT;
  IF NOT (NEW.department_id <=> OLD.department_id)
     AND EXISTS (SELECT 1 FROM dev_folder WHERE parent_folder_id = OLD.id LOCK IN SHARE MODE) THEN
    SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT = 'The department of a folder with subfolders cannot change';
  END IF;
  IF NEW.parent_folder_id IS NOT NULL AND NOT (NEW.parent_folder_id <=> OLD.parent_folder_id
                                               AND NEW.department_id <=> OLD.department_id) THEN
    SELECT department_id INTO v_department FROM dev_folder WHERE id = NEW.parent_folder_id LOCK IN SHARE MODE;
    IF NOT (v_department <=> NEW.department_id) THEN
      SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT = 'A subfolder has the department of its parent';
    END IF;
    SET v_ancestor = NEW.parent_folder_id;
    WHILE v_ancestor IS NOT NULL DO
      IF v_ancestor = OLD.id THEN
        SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT = 'A folder cannot be inside itself';
      END IF;
      SET v_ancestor = (SELECT parent_folder_id FROM dev_folder WHERE id = v_ancestor LOCK IN SHARE MODE);
    END WHILE;
  END IF;
END
*/;;
DELIMITER ;
/*!50003 SET sql_mode              = @saved_sql_mode */ ;
/*!50003 SET character_set_client  = @saved_cs_client */ ;
/*!50003 SET character_set_results = @saved_cs_results */ ;
/*!50003 SET collation_connection  = @saved_col_connection */ ;

--
-- Table structure for table `dev_folder_permission`
--

/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `dev_folder_permission` (
  `folder_id` int(11) NOT NULL,
  `role_id` int(11) NOT NULL,
  `access_level` enum('view','edit') NOT NULL DEFAULT 'view',
  PRIMARY KEY (`folder_id`,`role_id`),
  KEY `dev_fk_folder_permission_role_id` (`role_id`),
  CONSTRAINT `dev_fk_folder_permission_folder_id` FOREIGN KEY (`folder_id`) REFERENCES `dev_folder` (`id`) ON DELETE CASCADE,
  CONSTRAINT `dev_fk_folder_permission_role_id` FOREIGN KEY (`role_id`) REFERENCES `dev_role` (`id`) ON DELETE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Table structure for table `dev_image`
--

/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `dev_image` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `screen_id` int(11) NOT NULL,
  `image_key` varchar(100) NOT NULL,
  `description` varchar(255) DEFAULT NULL,
  PRIMARY KEY (`id`),
  UNIQUE KEY `dev_uq_image_key` (`screen_id`,`image_key`),
  CONSTRAINT `dev_fk_image_screen_id` FOREIGN KEY (`screen_id`) REFERENCES `dev_screen` (`id`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Table structure for table `dev_image_file`
--

/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `dev_image_file` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `name` varchar(255) NOT NULL,
  `mime_type` enum('image/png','image/jpeg','image/webp','image/svg+xml') NOT NULL,
  `content` mediumblob NOT NULL,
  `size_bytes` int(11) GENERATED ALWAYS AS (octet_length(`content`)) VIRTUAL,
  `uploaded_by` int(11) DEFAULT NULL,
  `created_at` datetime NOT NULL DEFAULT current_timestamp(),
  PRIMARY KEY (`id`),
  KEY `dev_fk_image_file_uploaded_by` (`uploaded_by`),
  CONSTRAINT `dev_fk_image_file_uploaded_by` FOREIGN KEY (`uploaded_by`) REFERENCES `dev_app_user` (`id`) ON DELETE SET NULL,
  CONSTRAINT `dev_image_file_chk1` CHECK (octet_length(`content`) between 1 and 5242880)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Table structure for table `dev_image_translation`
--

/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `dev_image_translation` (
  `image_id` int(11) NOT NULL,
  `language_code` char(2) NOT NULL,
  `file_id` int(11) NOT NULL,
  `alt_text` varchar(255) NOT NULL,
  `updated_by` int(11) DEFAULT NULL,
  `updated_at` datetime NOT NULL DEFAULT current_timestamp() ON UPDATE current_timestamp(),
  `row_version` int(11) NOT NULL DEFAULT 0,
  PRIMARY KEY (`image_id`,`language_code`),
  KEY `dev_fk_image_translation_language_code` (`language_code`),
  KEY `dev_fk_image_translation_file_id` (`file_id`),
  KEY `dev_fk_image_translation_updated_by` (`updated_by`),
  CONSTRAINT `dev_fk_image_translation_file_id` FOREIGN KEY (`file_id`) REFERENCES `dev_image_file` (`id`),
  CONSTRAINT `dev_fk_image_translation_image_id` FOREIGN KEY (`image_id`) REFERENCES `dev_image` (`id`) ON DELETE CASCADE,
  CONSTRAINT `dev_fk_image_translation_language_code` FOREIGN KEY (`language_code`) REFERENCES `dev_language` (`code`),
  CONSTRAINT `dev_fk_image_translation_updated_by` FOREIGN KEY (`updated_by`) REFERENCES `dev_app_user` (`id`) ON DELETE SET NULL
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Table structure for table `dev_invoice`
--

/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `dev_invoice` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `number` varchar(20) NOT NULL,
  `customer_id` int(11) NOT NULL,
  `issue_date` date NOT NULL,
  `due_date` date NOT NULL,
  `base_cents` int(11) NOT NULL,
  `tax_cents` int(11) NOT NULL,
  `total_cents` int(11) GENERATED ALWAYS AS (`base_cents` + `tax_cents`) VIRTUAL,
  `installments` tinyint(4) NOT NULL DEFAULT 1,
  `voided` tinyint(1) NOT NULL DEFAULT 0,
  `issued_by` int(11) NOT NULL,
  `created_at` datetime NOT NULL DEFAULT current_timestamp(),
  PRIMARY KEY (`id`),
  UNIQUE KEY `dev_uq_invoice_number` (`number`),
  KEY `dev_fk_invoice_customer_id` (`customer_id`),
  KEY `dev_fk_invoice_issued_by` (`issued_by`),
  CONSTRAINT `dev_fk_invoice_customer_id` FOREIGN KEY (`customer_id`) REFERENCES `dev_customer` (`id`),
  CONSTRAINT `dev_fk_invoice_issued_by` FOREIGN KEY (`issued_by`) REFERENCES `dev_app_user` (`id`),
  CONSTRAINT `dev_invoice_chk1` CHECK (`installments` between 1 and 3),
  CONSTRAINT `dev_invoice_chk2` CHECK (`due_date` >= `issue_date`),
  CONSTRAINT `dev_invoice_chk3` CHECK (`base_cents` >= 0 and `tax_cents` >= 0)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
/*!40101 SET character_set_client = @saved_cs_client */;
/*!50003 SET @saved_cs_client      = @@character_set_client */ ;
/*!50003 SET @saved_cs_results     = @@character_set_results */ ;
/*!50003 SET @saved_col_connection = @@collation_connection */ ;
/*!50003 SET character_set_client  = utf8mb4 */ ;
/*!50003 SET character_set_results = utf8mb4 */ ;
/*!50003 SET collation_connection  = utf8mb4_uca1400_ai_ci */ ;
/*!50003 SET @saved_sql_mode       = @@sql_mode */ ;
/*!50003 SET sql_mode              = 'STRICT_TRANS_TABLES,ERROR_FOR_DIVISION_BY_ZERO,NO_AUTO_CREATE_USER,NO_ENGINE_SUBSTITUTION' */ ;
DELIMITER ;;
/*!50003 CREATE*/ /*!50003 TRIGGER dev_trg_invoice_issued_update BEFORE UPDATE ON dev_invoice
FOR EACH ROW
BEGIN
  IF NOT (NEW.number = OLD.number AND NEW.customer_id = OLD.customer_id AND NEW.issue_date = OLD.issue_date
          AND NEW.base_cents = OLD.base_cents AND NEW.tax_cents = OLD.tax_cents) THEN
    SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT = 'An issued invoice cannot change: void it and issue another';
  END IF;
  IF NEW.installments < OLD.installments AND EXISTS (SELECT 1 FROM dev_payment WHERE invoice_id = OLD.id
       AND active_key = 1 AND installment_number > NEW.installments LOCK IN SHARE MODE) THEN
    SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT = 'The invoice has payments for the instalments removed';
  END IF;
END
*/;;
DELIMITER ;
/*!50003 SET sql_mode              = @saved_sql_mode */ ;
/*!50003 SET character_set_client  = @saved_cs_client */ ;
/*!50003 SET character_set_results = @saved_cs_results */ ;
/*!50003 SET collation_connection  = @saved_col_connection */ ;
/*!50003 SET @saved_cs_client      = @@character_set_client */ ;
/*!50003 SET @saved_cs_results     = @@character_set_results */ ;
/*!50003 SET @saved_col_connection = @@collation_connection */ ;
/*!50003 SET character_set_client  = utf8mb4 */ ;
/*!50003 SET character_set_results = utf8mb4 */ ;
/*!50003 SET collation_connection  = utf8mb4_uca1400_ai_ci */ ;
/*!50003 SET @saved_sql_mode       = @@sql_mode */ ;
/*!50003 SET sql_mode              = 'STRICT_TRANS_TABLES,ERROR_FOR_DIVISION_BY_ZERO,NO_AUTO_CREATE_USER,NO_ENGINE_SUBSTITUTION' */ ;
DELIMITER ;;
/*!50003 CREATE*/ /*!50003 TRIGGER dev_trg_invoice_issued_delete BEFORE DELETE ON dev_invoice
FOR EACH ROW
BEGIN
  SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT = 'An issued invoice cannot be deleted: void it';
END
*/;;
DELIMITER ;
/*!50003 SET sql_mode              = @saved_sql_mode */ ;
/*!50003 SET character_set_client  = @saved_cs_client */ ;
/*!50003 SET character_set_results = @saved_cs_results */ ;
/*!50003 SET collation_connection  = @saved_col_connection */ ;

--
-- Table structure for table `dev_language`
--

/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `dev_language` (
  `code` char(2) NOT NULL,
  `name` varchar(40) NOT NULL,
  `is_default` tinyint(1) NOT NULL DEFAULT 0,
  `active` tinyint(1) NOT NULL DEFAULT 1,
  `default_key` tinyint(4) GENERATED ALWAYS AS (if(`is_default` = 1,1,NULL)) VIRTUAL,
  PRIMARY KEY (`code`),
  UNIQUE KEY `dev_uq_language_name` (`name`),
  UNIQUE KEY `dev_uq_language_default` (`default_key`),
  CONSTRAINT `dev_language_chk1` CHECK (`is_default` = 0 or `active` = 1)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Table structure for table `dev_logistics_application`
--

/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `dev_logistics_application` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `collaborator_id` int(11) NOT NULL,
  `service` enum('driver','pickup_point') NOT NULL,
  `status` enum('pending','approved','rejected','revoked') NOT NULL DEFAULT 'pending',
  `requested_at` datetime NOT NULL DEFAULT current_timestamp(),
  `reviewed_by` int(11) DEFAULT NULL,
  `reviewed_at` datetime DEFAULT NULL,
  `reason` varchar(255) DEFAULT NULL,
  `open_key` tinyint(4) GENERATED ALWAYS AS (if(`status` in ('pending','approved'),1,NULL)) VIRTUAL,
  `row_version` int(11) NOT NULL DEFAULT 0,
  PRIMARY KEY (`id`),
  UNIQUE KEY `dev_uq_logistics_application_open` (`collaborator_id`,`service`,`open_key`),
  KEY `dev_idx_logistics_application_status` (`status`,`requested_at`),
  KEY `dev_fk_logistics_application_reviewed_by` (`reviewed_by`),
  CONSTRAINT `dev_fk_logistics_application_collaborator_id` FOREIGN KEY (`collaborator_id`) REFERENCES `dev_collaborator` (`id`),
  CONSTRAINT `dev_fk_logistics_application_reviewed_by` FOREIGN KEY (`reviewed_by`) REFERENCES `dev_app_user` (`id`),
  CONSTRAINT `dev_logistics_application_chk1` CHECK (`status` = 'pending' = (`reviewed_by` is null) and `status` = 'pending' = (`reviewed_at` is null)),
  CONSTRAINT `dev_logistics_application_chk2` CHECK (`status` not in ('rejected','revoked') or `reason` is not null)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Table structure for table `dev_manual_block`
--

/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `dev_manual_block` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `section_id` int(11) NOT NULL,
  `position` smallint(6) NOT NULL,
  `text_id` int(11) DEFAULT NULL,
  `image_id` int(11) DEFAULT NULL,
  PRIMARY KEY (`id`),
  UNIQUE KEY `dev_uq_manual_block_position` (`section_id`,`position`),
  KEY `dev_fk_manual_block_text_id` (`text_id`),
  KEY `dev_fk_manual_block_image_id` (`image_id`),
  CONSTRAINT `dev_fk_manual_block_image_id` FOREIGN KEY (`image_id`) REFERENCES `dev_image` (`id`),
  CONSTRAINT `dev_fk_manual_block_section_id` FOREIGN KEY (`section_id`) REFERENCES `dev_manual_section` (`id`) ON DELETE CASCADE,
  CONSTRAINT `dev_fk_manual_block_text_id` FOREIGN KEY (`text_id`) REFERENCES `dev_text` (`id`),
  CONSTRAINT `dev_manual_block_chk1` CHECK (`text_id` is null <> (`image_id` is null)),
  CONSTRAINT `dev_manual_block_chk2` CHECK (`position` > 0)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Table structure for table `dev_manual_section`
--

/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `dev_manual_section` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `parent_id` int(11) DEFAULT NULL,
  `position` smallint(6) NOT NULL,
  `title_text_id` int(11) NOT NULL,
  `screen_id` int(11) DEFAULT NULL,
  `department_id` int(11) DEFAULT NULL,
  `active` tinyint(1) NOT NULL DEFAULT 1,
  `row_version` int(11) NOT NULL DEFAULT 0,
  `root_key` int(11) GENERATED ALWAYS AS (ifnull(`parent_id`,0)) VIRTUAL,
  PRIMARY KEY (`id`),
  UNIQUE KEY `dev_uq_manual_section_position` (`root_key`,`position`),
  KEY `dev_fk_manual_section_parent_id` (`parent_id`),
  KEY `dev_fk_manual_section_title_text_id` (`title_text_id`),
  KEY `dev_fk_manual_section_screen_id` (`screen_id`),
  KEY `dev_fk_manual_section_department_id` (`department_id`),
  CONSTRAINT `dev_fk_manual_section_department_id` FOREIGN KEY (`department_id`) REFERENCES `dev_department` (`id`) ON DELETE SET NULL,
  CONSTRAINT `dev_fk_manual_section_parent_id` FOREIGN KEY (`parent_id`) REFERENCES `dev_manual_section` (`id`),
  CONSTRAINT `dev_fk_manual_section_screen_id` FOREIGN KEY (`screen_id`) REFERENCES `dev_screen` (`id`),
  CONSTRAINT `dev_fk_manual_section_title_text_id` FOREIGN KEY (`title_text_id`) REFERENCES `dev_text` (`id`),
  CONSTRAINT `dev_manual_section_chk1` CHECK (`position` > 0)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Table structure for table `dev_message`
--

/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `dev_message` (
  `id` bigint(20) NOT NULL AUTO_INCREMENT,
  `sender_id` int(11) NOT NULL,
  `reply_to_id` bigint(20) DEFAULT NULL,
  `subject` varchar(200) NOT NULL,
  `body` mediumtext NOT NULL,
  `status` enum('draft','sent','error') NOT NULL DEFAULT 'draft',
  `sent_at` datetime DEFAULT NULL,
  `created_at` datetime NOT NULL DEFAULT current_timestamp(),
  PRIMARY KEY (`id`),
  KEY `dev_fk_message_sender_id` (`sender_id`),
  KEY `dev_fk_message_reply_to_id` (`reply_to_id`),
  CONSTRAINT `dev_fk_message_reply_to_id` FOREIGN KEY (`reply_to_id`) REFERENCES `dev_message` (`id`) ON DELETE SET NULL,
  CONSTRAINT `dev_fk_message_sender_id` FOREIGN KEY (`sender_id`) REFERENCES `dev_app_user` (`id`),
  CONSTRAINT `dev_message_chk2` CHECK (`status` = 'sent' = (`sent_at` is not null))
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Table structure for table `dev_message_attachment`
--

/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `dev_message_attachment` (
  `id` bigint(20) NOT NULL AUTO_INCREMENT,
  `message_id` bigint(20) NOT NULL,
  `name` varchar(255) NOT NULL,
  `file_path` varchar(255) NOT NULL,
  `mime_type` varchar(100) NOT NULL,
  `size_bytes` bigint(20) NOT NULL,
  PRIMARY KEY (`id`),
  KEY `dev_fk_message_attachment_message_id` (`message_id`),
  CONSTRAINT `dev_fk_message_attachment_message_id` FOREIGN KEY (`message_id`) REFERENCES `dev_message` (`id`) ON DELETE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Table structure for table `dev_message_recipient`
--

/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `dev_message_recipient` (
  `id` bigint(20) NOT NULL AUTO_INCREMENT,
  `message_id` bigint(20) NOT NULL,
  `user_id` int(11) NOT NULL,
  `type` enum('to','cc') NOT NULL DEFAULT 'to',
  `read_at` datetime DEFAULT NULL,
  `archived` tinyint(1) NOT NULL DEFAULT 0,
  PRIMARY KEY (`id`),
  UNIQUE KEY `dev_uq_message_recipient_user` (`message_id`,`user_id`),
  KEY `dev_fk_message_recipient_user_id` (`user_id`),
  CONSTRAINT `dev_fk_message_recipient_message_id` FOREIGN KEY (`message_id`) REFERENCES `dev_message` (`id`) ON DELETE CASCADE,
  CONSTRAINT `dev_fk_message_recipient_user_id` FOREIGN KEY (`user_id`) REFERENCES `dev_app_user` (`id`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Table structure for table `dev_order_line`
--

/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `dev_order_line` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `order_id` int(11) NOT NULL,
  `product_id` int(11) NOT NULL,
  `quantity` int(11) NOT NULL,
  `unit_price_cents` int(11) NOT NULL,
  `vat_rate` decimal(5,2) NOT NULL,
  `agreement_id` int(11) DEFAULT NULL,
  `payout_id` int(11) DEFAULT NULL,
  PRIMARY KEY (`id`),
  KEY `dev_fk_order_line_product_id` (`product_id`),
  KEY `dev_fk_order_line_order_id` (`order_id`),
  KEY `dev_fk_order_line_agreement_id` (`agreement_id`),
  KEY `dev_fk_order_line_payout_id` (`payout_id`),
  CONSTRAINT `dev_fk_order_line_agreement_id` FOREIGN KEY (`agreement_id`) REFERENCES `dev_sales_agreement` (`id`),
  CONSTRAINT `dev_fk_order_line_order_id` FOREIGN KEY (`order_id`) REFERENCES `dev_customer_order` (`id`),
  CONSTRAINT `dev_fk_order_line_payout_id` FOREIGN KEY (`payout_id`) REFERENCES `dev_seller_payout` (`id`),
  CONSTRAINT `dev_fk_order_line_product_id` FOREIGN KEY (`product_id`) REFERENCES `dev_product` (`id`),
  CONSTRAINT `dev_order_line_chk1` CHECK (`quantity` > 0),
  CONSTRAINT `dev_order_line_chk2` CHECK (`unit_price_cents` >= 0),
  CONSTRAINT `dev_order_line_chk3` CHECK (`payout_id` is null or `agreement_id` is not null)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
/*!40101 SET character_set_client = @saved_cs_client */;
/*!50003 SET @saved_cs_client      = @@character_set_client */ ;
/*!50003 SET @saved_cs_results     = @@character_set_results */ ;
/*!50003 SET @saved_col_connection = @@collation_connection */ ;
/*!50003 SET character_set_client  = utf8mb4 */ ;
/*!50003 SET character_set_results = utf8mb4 */ ;
/*!50003 SET collation_connection  = utf8mb4_uca1400_ai_ci */ ;
/*!50003 SET @saved_sql_mode       = @@sql_mode */ ;
/*!50003 SET sql_mode              = 'STRICT_TRANS_TABLES,ERROR_FOR_DIVISION_BY_ZERO,NO_AUTO_CREATE_USER,NO_ENGINE_SUBSTITUTION' */ ;
DELIMITER ;;
/*!50003 CREATE*/ /*!50003 TRIGGER dev_trg_order_line_payout_insert BEFORE INSERT ON dev_order_line
FOR EACH ROW
BEGIN
  DECLARE v_seller INT;
  DECLARE v_agreement INT;
  IF NEW.payout_id IS NOT NULL THEN
    SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT = 'A new order line cannot belong to a payout';
  END IF;
  SET v_seller = (SELECT collaborator_id FROM dev_product WHERE id = NEW.product_id LOCK IN SHARE MODE);
  IF v_seller IS NOT NULL THEN
    SET v_agreement = (SELECT a.id FROM dev_sales_agreement a
      JOIN dev_sales_negotiation_step s ON s.agreement_id = a.id AND s.sequence = a.accepted_sequence
      JOIN dev_collaborator c ON c.id = a.collaborator_id AND c.active = 1
      WHERE a.collaborator_id = v_seller AND a.status = 'agreed' AND s.start_date <= UTC_DATE()
        AND (a.end_date IS NULL OR a.end_date >= UTC_DATE()) LOCK IN SHARE MODE);
    IF v_agreement IS NULL THEN
      SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT = 'The seller has no agreement in force';
    END IF;
  END IF;
  SET NEW.agreement_id = v_agreement;
END
*/;;
DELIMITER ;
/*!50003 SET sql_mode              = @saved_sql_mode */ ;
/*!50003 SET character_set_client  = @saved_cs_client */ ;
/*!50003 SET character_set_results = @saved_cs_results */ ;
/*!50003 SET collation_connection  = @saved_col_connection */ ;
/*!50003 SET @saved_cs_client      = @@character_set_client */ ;
/*!50003 SET @saved_cs_results     = @@character_set_results */ ;
/*!50003 SET @saved_col_connection = @@collation_connection */ ;
/*!50003 SET character_set_client  = utf8mb4 */ ;
/*!50003 SET character_set_results = utf8mb4 */ ;
/*!50003 SET collation_connection  = utf8mb4_uca1400_ai_ci */ ;
/*!50003 SET @saved_sql_mode       = @@sql_mode */ ;
/*!50003 SET sql_mode              = 'STRICT_TRANS_TABLES,ERROR_FOR_DIVISION_BY_ZERO,NO_AUTO_CREATE_USER,NO_ENGINE_SUBSTITUTION' */ ;
DELIMITER ;;
/*!50003 CREATE*/ /*!50003 TRIGGER dev_trg_order_line_payout_update BEFORE UPDATE ON dev_order_line
FOR EACH ROW
BEGIN
  DECLARE v_payee INT;
  IF NOT (NEW.agreement_id <=> OLD.agreement_id) THEN
    SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT = 'The seller and the commission of a sale cannot change';
  END IF;
  IF NEW.product_id <> OLD.product_id AND (OLD.agreement_id IS NOT NULL
       OR (SELECT collaborator_id FROM dev_product WHERE id = NEW.product_id) IS NOT NULL) THEN
    SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT = 'The product of a marketplace sale cannot change: delete the line';
  END IF;
  IF OLD.payout_id IS NOT NULL OR NEW.payout_id IS NOT NULL THEN
    IF EXISTS (SELECT 1 FROM dev_seller_payout WHERE id IN (OLD.payout_id, NEW.payout_id)
               AND paid_at IS NOT NULL LOCK IN SHARE MODE) THEN
      SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT = 'The payout of this order line is already paid';
    END IF;
    IF NEW.payout_id IS NOT NULL THEN
      SET v_payee = (SELECT collaborator_id FROM dev_seller_payout WHERE id = NEW.payout_id LOCK IN SHARE MODE);
      IF NOT (v_payee <=> (SELECT collaborator_id FROM dev_sales_agreement WHERE id = NEW.agreement_id)) THEN
        SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT = 'The payout and the sale belong to different sellers';
      END IF;
    END IF;
  END IF;
END
*/;;
DELIMITER ;
/*!50003 SET sql_mode              = @saved_sql_mode */ ;
/*!50003 SET character_set_client  = @saved_cs_client */ ;
/*!50003 SET character_set_results = @saved_cs_results */ ;
/*!50003 SET collation_connection  = @saved_col_connection */ ;
/*!50003 SET @saved_cs_client      = @@character_set_client */ ;
/*!50003 SET @saved_cs_results     = @@character_set_results */ ;
/*!50003 SET @saved_col_connection = @@collation_connection */ ;
/*!50003 SET character_set_client  = utf8mb4 */ ;
/*!50003 SET character_set_results = utf8mb4 */ ;
/*!50003 SET collation_connection  = utf8mb4_uca1400_ai_ci */ ;
/*!50003 SET @saved_sql_mode       = @@sql_mode */ ;
/*!50003 SET sql_mode              = 'STRICT_TRANS_TABLES,ERROR_FOR_DIVISION_BY_ZERO,NO_AUTO_CREATE_USER,NO_ENGINE_SUBSTITUTION' */ ;
DELIMITER ;;
/*!50003 CREATE*/ /*!50003 TRIGGER dev_trg_order_line_payout_delete BEFORE DELETE ON dev_order_line
FOR EACH ROW
BEGIN
  IF EXISTS (SELECT 1 FROM dev_seller_payout WHERE id = OLD.payout_id AND paid_at IS NOT NULL LOCK IN SHARE MODE) THEN
    SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT = 'The payout of this order line is already paid';
  END IF;
END
*/;;
DELIMITER ;
/*!50003 SET sql_mode              = @saved_sql_mode */ ;
/*!50003 SET character_set_client  = @saved_cs_client */ ;
/*!50003 SET character_set_results = @saved_cs_results */ ;
/*!50003 SET collation_connection  = @saved_col_connection */ ;

--
-- Table structure for table `dev_payment`
--

/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `dev_payment` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `invoice_id` int(11) DEFAULT NULL,
  `shipment_id` int(11) DEFAULT NULL,
  `amount_cents` int(11) NOT NULL,
  `method` enum('cash','card','redsys','bank_transfer') NOT NULL,
  `installment_number` tinyint(4) NOT NULL DEFAULT 1,
  `status` enum('pending','collected','failed','refunded') NOT NULL DEFAULT 'pending',
  `redsys_reference` varchar(40) DEFAULT NULL,
  `scheduled_date` date DEFAULT NULL,
  `paid_at` datetime DEFAULT NULL,
  `recorded_by` int(11) DEFAULT NULL,
  `active_key` tinyint(4) GENERATED ALWAYS AS (if(`status` in ('pending','collected'),1,NULL)) VIRTUAL,
  PRIMARY KEY (`id`),
  UNIQUE KEY `dev_uq_payment_redsys_reference` (`redsys_reference`),
  UNIQUE KEY `dev_uq_payment_invoice_installment` (`invoice_id`,`installment_number`,`active_key`),
  UNIQUE KEY `dev_uq_payment_shipment_installment` (`shipment_id`,`installment_number`,`active_key`),
  KEY `dev_fk_payment_recorded_by` (`recorded_by`),
  CONSTRAINT `dev_fk_payment_invoice_id` FOREIGN KEY (`invoice_id`) REFERENCES `dev_invoice` (`id`),
  CONSTRAINT `dev_fk_payment_recorded_by` FOREIGN KEY (`recorded_by`) REFERENCES `dev_app_user` (`id`) ON DELETE SET NULL,
  CONSTRAINT `dev_fk_payment_shipment_id` FOREIGN KEY (`shipment_id`) REFERENCES `dev_shipment` (`id`),
  CONSTRAINT `dev_payment_chk1` CHECK (`invoice_id` is null <> (`shipment_id` is null)),
  CONSTRAINT `dev_payment_chk2` CHECK (`amount_cents` >= 0),
  CONSTRAINT `dev_payment_chk3` CHECK (`installment_number` between 1 and 3),
  CONSTRAINT `dev_payment_chk4` CHECK (`status` in ('collected','refunded') = (`paid_at` is not null))
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
/*!40101 SET character_set_client = @saved_cs_client */;
/*!50003 SET @saved_cs_client      = @@character_set_client */ ;
/*!50003 SET @saved_cs_results     = @@character_set_results */ ;
/*!50003 SET @saved_col_connection = @@collation_connection */ ;
/*!50003 SET character_set_client  = utf8mb4 */ ;
/*!50003 SET character_set_results = utf8mb4 */ ;
/*!50003 SET collation_connection  = utf8mb4_uca1400_ai_ci */ ;
/*!50003 SET @saved_sql_mode       = @@sql_mode */ ;
/*!50003 SET sql_mode              = 'STRICT_TRANS_TABLES,ERROR_FOR_DIVISION_BY_ZERO,NO_AUTO_CREATE_USER,NO_ENGINE_SUBSTITUTION' */ ;
DELIMITER ;;
/*!50003 CREATE*/ /*!50003 TRIGGER dev_trg_payment_invoice_insert BEFORE INSERT ON dev_payment
FOR EACH ROW
BEGIN
  DECLARE v_total INT;
  DECLARE v_installments INT;
  DECLARE v_voided INT;
  DECLARE v_paid BIGINT;
  IF NEW.invoice_id IS NOT NULL AND NEW.status IN ('pending', 'collected') THEN
    SELECT base_cents + tax_cents, installments, voided INTO v_total, v_installments, v_voided
      FROM dev_invoice WHERE id = NEW.invoice_id FOR UPDATE;
    SELECT COALESCE(SUM(amount_cents), 0) INTO v_paid FROM dev_payment
      WHERE invoice_id = NEW.invoice_id AND status IN ('pending', 'collected') LOCK IN SHARE MODE;
    IF v_voided = 1 THEN
      SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT = 'The invoice is voided';
    END IF;
    IF NEW.installment_number > v_installments THEN
      SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT = 'The invoice does not have that instalment';
    END IF;
    IF v_paid + NEW.amount_cents > v_total THEN
      SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT = 'The payments are more than the total of the invoice';
    END IF;
  END IF;
END
*/;;
DELIMITER ;
/*!50003 SET sql_mode              = @saved_sql_mode */ ;
/*!50003 SET character_set_client  = @saved_cs_client */ ;
/*!50003 SET character_set_results = @saved_cs_results */ ;
/*!50003 SET collation_connection  = @saved_col_connection */ ;
/*!50003 SET @saved_cs_client      = @@character_set_client */ ;
/*!50003 SET @saved_cs_results     = @@character_set_results */ ;
/*!50003 SET @saved_col_connection = @@collation_connection */ ;
/*!50003 SET character_set_client  = utf8mb4 */ ;
/*!50003 SET character_set_results = utf8mb4 */ ;
/*!50003 SET collation_connection  = utf8mb4_uca1400_ai_ci */ ;
/*!50003 SET @saved_sql_mode       = @@sql_mode */ ;
/*!50003 SET sql_mode              = 'STRICT_TRANS_TABLES,ERROR_FOR_DIVISION_BY_ZERO,NO_AUTO_CREATE_USER,NO_ENGINE_SUBSTITUTION' */ ;
DELIMITER ;;
/*!50003 CREATE*/ /*!50003 TRIGGER dev_trg_payment_invoice_update BEFORE UPDATE ON dev_payment
FOR EACH ROW
BEGIN
  DECLARE v_total INT;
  DECLARE v_installments INT;
  DECLARE v_voided INT;
  DECLARE v_paid BIGINT;
  -- Collecting a pending payment changes none of these, so it is not checked.
  IF NEW.invoice_id IS NOT NULL AND NEW.status IN ('pending', 'collected')
     AND NOT (OLD.invoice_id <=> NEW.invoice_id AND OLD.status IN ('pending', 'collected')
              AND OLD.installment_number = NEW.installment_number AND OLD.amount_cents >= NEW.amount_cents) THEN
    SELECT base_cents + tax_cents, installments, voided INTO v_total, v_installments, v_voided
      FROM dev_invoice WHERE id = NEW.invoice_id FOR UPDATE;
    SELECT COALESCE(SUM(amount_cents), 0) INTO v_paid FROM dev_payment
      WHERE invoice_id = NEW.invoice_id AND status IN ('pending', 'collected') AND id <> OLD.id LOCK IN SHARE MODE;
    IF v_voided = 1 THEN
      SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT = 'The invoice is voided';
    END IF;
    IF NEW.installment_number > v_installments THEN
      SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT = 'The invoice does not have that instalment';
    END IF;
    IF v_paid + NEW.amount_cents > v_total THEN
      SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT = 'The payments are more than the total of the invoice';
    END IF;
  END IF;
END
*/;;
DELIMITER ;
/*!50003 SET sql_mode              = @saved_sql_mode */ ;
/*!50003 SET character_set_client  = @saved_cs_client */ ;
/*!50003 SET character_set_results = @saved_cs_results */ ;
/*!50003 SET collation_connection  = @saved_col_connection */ ;
/*!50003 SET @saved_cs_client      = @@character_set_client */ ;
/*!50003 SET @saved_cs_results     = @@character_set_results */ ;
/*!50003 SET @saved_col_connection = @@collation_connection */ ;
/*!50003 SET character_set_client  = utf8mb4 */ ;
/*!50003 SET character_set_results = utf8mb4 */ ;
/*!50003 SET collation_connection  = utf8mb4_uca1400_ai_ci */ ;
/*!50003 SET @saved_sql_mode       = @@sql_mode */ ;
/*!50003 SET sql_mode              = 'STRICT_TRANS_TABLES,ERROR_FOR_DIVISION_BY_ZERO,NO_AUTO_CREATE_USER,NO_ENGINE_SUBSTITUTION' */ ;
DELIMITER ;;
/*!50003 CREATE*/ /*!50003 TRIGGER dev_trg_payment_collected_delete BEFORE DELETE ON dev_payment
FOR EACH ROW
BEGIN
  IF OLD.status IN ('collected', 'refunded') THEN
    SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT = 'A collected payment cannot be deleted: refund it';
  END IF;
END
*/;;
DELIMITER ;
/*!50003 SET sql_mode              = @saved_sql_mode */ ;
/*!50003 SET character_set_client  = @saved_cs_client */ ;
/*!50003 SET character_set_results = @saved_cs_results */ ;
/*!50003 SET collation_connection  = @saved_col_connection */ ;

--
-- Table structure for table `dev_permission`
--

/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `dev_permission` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `code` varchar(80) NOT NULL,
  `description` varchar(255) DEFAULT NULL,
  `department_id` int(11) DEFAULT NULL,
  PRIMARY KEY (`id`),
  UNIQUE KEY `dev_uq_permission_code` (`code`),
  KEY `dev_fk_permission_department_id` (`department_id`),
  CONSTRAINT `dev_fk_permission_department_id` FOREIGN KEY (`department_id`) REFERENCES `dev_department` (`id`) ON DELETE SET NULL
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Table structure for table `dev_pickup_point`
--

/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `dev_pickup_point` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `name` varchar(150) NOT NULL,
  `type` enum('own','external') NOT NULL,
  `tax_id` varchar(15) DEFAULT NULL,
  `phone` varchar(20) DEFAULT NULL,
  `email` varchar(150) DEFAULT NULL,
  `address` varchar(200) NOT NULL,
  `postal_code` char(5) NOT NULL,
  `city` varchar(80) NOT NULL,
  `latitude` decimal(9,6) NOT NULL,
  `longitude` decimal(9,6) NOT NULL,
  `capacity` int(11) DEFAULT NULL,
  `commission_pct` decimal(5,2) NOT NULL DEFAULT 0.00,
  `user_id` int(11) DEFAULT NULL,
  `collaborator_id` int(11) DEFAULT NULL,
  `active` tinyint(1) NOT NULL DEFAULT 1,
  `created_by` int(11) DEFAULT NULL,
  `created_at` datetime NOT NULL DEFAULT current_timestamp(),
  `row_version` int(11) NOT NULL DEFAULT 0,
  PRIMARY KEY (`id`),
  UNIQUE KEY `dev_uq_pickup_point_user_id` (`user_id`),
  KEY `dev_fk_pickup_point_created_by` (`created_by`),
  KEY `dev_fk_pickup_point_collaborator_id` (`collaborator_id`),
  CONSTRAINT `dev_fk_pickup_point_collaborator_id` FOREIGN KEY (`collaborator_id`) REFERENCES `dev_collaborator` (`id`),
  CONSTRAINT `dev_fk_pickup_point_created_by` FOREIGN KEY (`created_by`) REFERENCES `dev_app_user` (`id`),
  CONSTRAINT `dev_fk_pickup_point_user_id` FOREIGN KEY (`user_id`) REFERENCES `dev_app_user` (`id`) ON DELETE SET NULL,
  CONSTRAINT `dev_pickup_point_chk1` CHECK (`commission_pct` between 0 and 100),
  CONSTRAINT `dev_pickup_point_chk4` CHECK (`latitude` between -90 and 90 and `longitude` between -180 and 180),
  CONSTRAINT `dev_pickup_point_chk5` CHECK (`postal_code` regexp '^[0-9]{5}$'),
  CONSTRAINT `dev_pickup_point_chk2` CHECK (`collaborator_id` is null or `type` = 'external' and `tax_id` is null),
  CONSTRAINT `dev_pickup_point_chk3` CHECK (`capacity` is null or `capacity` > 0)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
/*!40101 SET character_set_client = @saved_cs_client */;
/*!50003 SET @saved_cs_client      = @@character_set_client */ ;
/*!50003 SET @saved_cs_results     = @@character_set_results */ ;
/*!50003 SET @saved_col_connection = @@collation_connection */ ;
/*!50003 SET character_set_client  = utf8mb4 */ ;
/*!50003 SET character_set_results = utf8mb4 */ ;
/*!50003 SET collation_connection  = utf8mb4_uca1400_ai_ci */ ;
/*!50003 SET @saved_sql_mode       = @@sql_mode */ ;
/*!50003 SET sql_mode              = 'STRICT_TRANS_TABLES,ERROR_FOR_DIVISION_BY_ZERO,NO_AUTO_CREATE_USER,NO_ENGINE_SUBSTITUTION' */ ;
DELIMITER ;;
/*!50003 CREATE*/ /*!50003 TRIGGER dev_trg_pickup_point_collaborator_insert BEFORE INSERT ON dev_pickup_point
FOR EACH ROW
BEGIN
  IF NEW.collaborator_id IS NOT NULL THEN
    IF NEW.user_id IS NOT NULL THEN
      SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT = 'The account of an outside point is the one of its collaborator';
    END IF;
    IF NEW.active = 1 AND NOT EXISTS (SELECT 1 FROM dev_logistics_application WHERE collaborator_id = NEW.collaborator_id
         AND service = 'pickup_point' AND status = 'approved' LOCK IN SHARE MODE) THEN
      SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT = 'The collaborator is not approved as a pickup point';
    END IF;
  END IF;
END
*/;;
DELIMITER ;
/*!50003 SET sql_mode              = @saved_sql_mode */ ;
/*!50003 SET character_set_client  = @saved_cs_client */ ;
/*!50003 SET character_set_results = @saved_cs_results */ ;
/*!50003 SET collation_connection  = @saved_col_connection */ ;
/*!50003 SET @saved_cs_client      = @@character_set_client */ ;
/*!50003 SET @saved_cs_results     = @@character_set_results */ ;
/*!50003 SET @saved_col_connection = @@collation_connection */ ;
/*!50003 SET character_set_client  = utf8mb4 */ ;
/*!50003 SET character_set_results = utf8mb4 */ ;
/*!50003 SET collation_connection  = utf8mb4_uca1400_ai_ci */ ;
/*!50003 SET @saved_sql_mode       = @@sql_mode */ ;
/*!50003 SET sql_mode              = 'STRICT_TRANS_TABLES,ERROR_FOR_DIVISION_BY_ZERO,NO_AUTO_CREATE_USER,NO_ENGINE_SUBSTITUTION' */ ;
DELIMITER ;;
/*!50003 CREATE*/ /*!50003 TRIGGER dev_trg_pickup_point_collaborator_update BEFORE UPDATE ON dev_pickup_point
FOR EACH ROW
BEGIN
  IF NEW.collaborator_id IS NOT NULL THEN
    IF NEW.user_id IS NOT NULL THEN
      SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT = 'The account of an outside point is the one of its collaborator';
    END IF;
    IF NEW.active = 1 AND NOT (OLD.active = 1 AND NEW.collaborator_id <=> OLD.collaborator_id)
       AND NOT EXISTS (SELECT 1 FROM dev_logistics_application WHERE collaborator_id = NEW.collaborator_id
         AND service = 'pickup_point' AND status = 'approved' LOCK IN SHARE MODE) THEN
      SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT = 'The collaborator is not approved as a pickup point';
    END IF;
  END IF;
END
*/;;
DELIMITER ;
/*!50003 SET sql_mode              = @saved_sql_mode */ ;
/*!50003 SET character_set_client  = @saved_cs_client */ ;
/*!50003 SET character_set_results = @saved_cs_results */ ;
/*!50003 SET collation_connection  = @saved_col_connection */ ;

--
-- Table structure for table `dev_pickup_point_hours`
--

/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `dev_pickup_point_hours` (
  `pickup_point_id` int(11) NOT NULL,
  `weekday` tinyint(4) NOT NULL,
  `opens_at` time NOT NULL,
  `closes_at` time NOT NULL,
  PRIMARY KEY (`pickup_point_id`,`weekday`,`opens_at`),
  CONSTRAINT `dev_fk_pickup_point_hours_pickup_point_id` FOREIGN KEY (`pickup_point_id`) REFERENCES `dev_pickup_point` (`id`) ON DELETE CASCADE,
  CONSTRAINT `dev_pickup_point_hours_chk1` CHECK (`weekday` between 1 and 7),
  CONSTRAINT `dev_pickup_point_hours_chk2` CHECK (`closes_at` > `opens_at`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Table structure for table `dev_product`
--

/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `dev_product` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `supplier_id` int(11) DEFAULT NULL,
  `collaborator_id` int(11) DEFAULT NULL,
  `reference` varchar(40) NOT NULL,
  `name` varchar(150) NOT NULL,
  `description` text DEFAULT NULL,
  `is_own` tinyint(1) NOT NULL DEFAULT 0,
  `price_cents` int(11) DEFAULT NULL,
  `vat_rate` decimal(5,2) NOT NULL DEFAULT 21.00,
  `weight_g` int(11) DEFAULT NULL,
  `stock` int(11) DEFAULT NULL,
  `min_stock` int(11) DEFAULT NULL,
  `active` tinyint(1) NOT NULL DEFAULT 1,
  `created_at` datetime NOT NULL DEFAULT current_timestamp(),
  `updated_at` datetime NOT NULL DEFAULT current_timestamp() ON UPDATE current_timestamp(),
  `row_version` int(11) NOT NULL DEFAULT 0,
  PRIMARY KEY (`id`),
  UNIQUE KEY `dev_uq_product_reference` (`reference`),
  KEY `dev_fk_product_supplier_id` (`supplier_id`),
  KEY `dev_fk_product_collaborator_id` (`collaborator_id`),
  CONSTRAINT `dev_fk_product_collaborator_id` FOREIGN KEY (`collaborator_id`) REFERENCES `dev_collaborator` (`id`),
  CONSTRAINT `dev_fk_product_supplier_id` FOREIGN KEY (`supplier_id`) REFERENCES `dev_supplier` (`id`) ON DELETE SET NULL,
  CONSTRAINT `dev_product_chk1` CHECK (`price_cents` is null or `price_cents` >= 0),
  CONSTRAINT `dev_product_chk2` CHECK (`vat_rate` >= 0),
  CONSTRAINT `dev_product_chk3` CHECK (`stock` is null or `stock` >= 0),
  CONSTRAINT `dev_product_chk4` CHECK (`min_stock` is null or `min_stock` >= 0),
  CONSTRAINT `dev_product_chk5` CHECK (`collaborator_id` is null or `is_own` = 0 and `price_cents` is not null)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
/*!40101 SET character_set_client = @saved_cs_client */;
/*!50003 SET @saved_cs_client      = @@character_set_client */ ;
/*!50003 SET @saved_cs_results     = @@character_set_results */ ;
/*!50003 SET @saved_col_connection = @@collation_connection */ ;
/*!50003 SET character_set_client  = utf8mb4 */ ;
/*!50003 SET character_set_results = utf8mb4 */ ;
/*!50003 SET collation_connection  = utf8mb4_uca1400_ai_ci */ ;
/*!50003 SET @saved_sql_mode       = @@sql_mode */ ;
/*!50003 SET sql_mode              = 'STRICT_TRANS_TABLES,ERROR_FOR_DIVISION_BY_ZERO,NO_AUTO_CREATE_USER,NO_ENGINE_SUBSTITUTION' */ ;
DELIMITER ;;
/*!50003 CREATE*/ /*!50003 TRIGGER dev_trg_product_collaborator_insert BEFORE INSERT ON dev_product
FOR EACH ROW
BEGIN
  IF NEW.collaborator_id IS NOT NULL THEN
    IF NEW.supplier_id IS NOT NULL THEN
      SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT = 'A marketplace product has a seller, not a supplier';
    END IF;
    IF NOT EXISTS (SELECT 1 FROM dev_v_collaborator WHERE id = NEW.collaborator_id AND is_seller = 1) THEN
      SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT = 'The seller has no agreement in force';
    END IF;
  END IF;
END
*/;;
DELIMITER ;
/*!50003 SET sql_mode              = @saved_sql_mode */ ;
/*!50003 SET character_set_client  = @saved_cs_client */ ;
/*!50003 SET character_set_results = @saved_cs_results */ ;
/*!50003 SET collation_connection  = @saved_col_connection */ ;
/*!50003 SET @saved_cs_client      = @@character_set_client */ ;
/*!50003 SET @saved_cs_results     = @@character_set_results */ ;
/*!50003 SET @saved_col_connection = @@collation_connection */ ;
/*!50003 SET character_set_client  = utf8mb4 */ ;
/*!50003 SET character_set_results = utf8mb4 */ ;
/*!50003 SET collation_connection  = utf8mb4_uca1400_ai_ci */ ;
/*!50003 SET @saved_sql_mode       = @@sql_mode */ ;
/*!50003 SET sql_mode              = 'STRICT_TRANS_TABLES,ERROR_FOR_DIVISION_BY_ZERO,NO_AUTO_CREATE_USER,NO_ENGINE_SUBSTITUTION' */ ;
DELIMITER ;;
/*!50003 CREATE*/ /*!50003 TRIGGER dev_trg_product_collaborator_update BEFORE UPDATE ON dev_product
FOR EACH ROW
BEGIN
  IF NEW.collaborator_id IS NOT NULL THEN
    IF NEW.supplier_id IS NOT NULL THEN
      SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT = 'A marketplace product has a seller, not a supplier';
    END IF;
    IF (NOT (NEW.collaborator_id <=> OLD.collaborator_id) OR (NEW.active = 1 AND OLD.active = 0))
       AND NOT EXISTS (SELECT 1 FROM dev_v_collaborator WHERE id = NEW.collaborator_id AND is_seller = 1) THEN
      SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT = 'The seller has no agreement in force';
    END IF;
  END IF;
END
*/;;
DELIMITER ;
/*!50003 SET sql_mode              = @saved_sql_mode */ ;
/*!50003 SET character_set_client  = @saved_cs_client */ ;
/*!50003 SET character_set_results = @saved_cs_results */ ;
/*!50003 SET collation_connection  = @saved_col_connection */ ;

--
-- Table structure for table `dev_province`
--

/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `dev_province` (
  `code` char(2) NOT NULL,
  `name` varchar(80) NOT NULL,
  PRIMARY KEY (`code`),
  UNIQUE KEY `dev_uq_province_name` (`name`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Table structure for table `dev_rate`
--

/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `dev_rate` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `type` enum('letter','parcel') NOT NULL,
  `name` varchar(80) NOT NULL,
  `max_weight_g` int(11) NOT NULL,
  `max_length_cm` smallint(6) DEFAULT NULL,
  `max_width_cm` smallint(6) DEFAULT NULL,
  `max_height_cm` smallint(6) DEFAULT NULL,
  `price_cents` int(11) NOT NULL,
  `active` tinyint(1) NOT NULL DEFAULT 1,
  `updated_at` datetime NOT NULL DEFAULT current_timestamp() ON UPDATE current_timestamp(),
  `row_version` int(11) NOT NULL DEFAULT 0,
  PRIMARY KEY (`id`),
  CONSTRAINT `dev_rate_chk1` CHECK (`max_weight_g` > 0),
  CONSTRAINT `dev_rate_chk2` CHECK (`price_cents` >= 0)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Table structure for table `dev_role`
--

/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `dev_role` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `name` varchar(60) NOT NULL,
  `department_id` int(11) DEFAULT NULL,
  `description` varchar(255) DEFAULT NULL,
  `created_by` int(11) NOT NULL,
  `created_at` datetime NOT NULL DEFAULT current_timestamp(),
  `department_key` int(11) GENERATED ALWAYS AS (ifnull(`department_id`,0)) VIRTUAL,
  PRIMARY KEY (`id`),
  UNIQUE KEY `dev_uq_role_department_name` (`department_id`,`name`),
  UNIQUE KEY `dev_uq_role_name` (`department_key`,`name`),
  KEY `dev_fk_role_created_by` (`created_by`),
  CONSTRAINT `dev_fk_role_created_by` FOREIGN KEY (`created_by`) REFERENCES `dev_app_user` (`id`),
  CONSTRAINT `dev_fk_role_department_id` FOREIGN KEY (`department_id`) REFERENCES `dev_department` (`id`) ON DELETE SET NULL
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Table structure for table `dev_role_permission`
--

/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `dev_role_permission` (
  `role_id` int(11) NOT NULL,
  `permission_id` int(11) NOT NULL,
  PRIMARY KEY (`role_id`,`permission_id`),
  KEY `dev_fk_role_permission_permission_id` (`permission_id`),
  CONSTRAINT `dev_fk_role_permission_permission_id` FOREIGN KEY (`permission_id`) REFERENCES `dev_permission` (`id`) ON DELETE CASCADE,
  CONSTRAINT `dev_fk_role_permission_role_id` FOREIGN KEY (`role_id`) REFERENCES `dev_role` (`id`) ON DELETE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Table structure for table `dev_route`
--

/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `dev_route` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `assignment_id` int(11) NOT NULL,
  `status` enum('proposed','confirmed','in_progress','closed') NOT NULL DEFAULT 'proposed',
  `deviation_threshold_m` int(11) NOT NULL DEFAULT 500,
  `route_geometry` longtext CHARACTER SET utf8mb4 COLLATE utf8mb4_bin DEFAULT NULL CHECK (json_valid(`route_geometry`)),
  `confirmed_by` int(11) DEFAULT NULL,
  `confirmed_at` datetime DEFAULT NULL,
  `started_at` datetime DEFAULT NULL,
  `finished_at` datetime DEFAULT NULL,
  `open_key` tinyint(4) GENERATED ALWAYS AS (if(`status` <> 'closed',1,NULL)) VIRTUAL,
  `row_version` int(11) NOT NULL DEFAULT 0,
  PRIMARY KEY (`id`),
  UNIQUE KEY `dev_uq_route_open_assignment` (`assignment_id`,`open_key`),
  KEY `dev_fk_route_confirmed_by` (`confirmed_by`),
  CONSTRAINT `dev_fk_route_assignment_id` FOREIGN KEY (`assignment_id`) REFERENCES `dev_vehicle_assignment` (`id`),
  CONSTRAINT `dev_fk_route_confirmed_by` FOREIGN KEY (`confirmed_by`) REFERENCES `dev_app_user` (`id`) ON DELETE SET NULL,
  CONSTRAINT `dev_route_chk1` CHECK (`deviation_threshold_m` > 0),
  CONSTRAINT `dev_route_chk2` CHECK (`finished_at` is null or `started_at` is not null and `finished_at` >= `started_at`),
  CONSTRAINT `dev_route_chk3` CHECK (`status` in ('proposed','confirmed') and `started_at` is null and `finished_at` is null or `status` = 'in_progress' and `started_at` is not null and `finished_at` is null or `status` = 'closed' and `started_at` is null = (`finished_at` is null))
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Table structure for table `dev_route_stop`
--

/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `dev_route_stop` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `route_id` int(11) NOT NULL,
  `stop_order` smallint(6) NOT NULL,
  `type` enum('delivery','pickup','pickup_point') NOT NULL,
  `shipment_id` int(11) DEFAULT NULL,
  `pickup_point_id` int(11) DEFAULT NULL,
  `estimated_time` datetime DEFAULT NULL,
  `actual_time` datetime DEFAULT NULL,
  `status` enum('pending','done','cancelled','failed','reassigned') NOT NULL DEFAULT 'pending',
  `failure_reason` varchar(255) DEFAULT NULL,
  `reassigned_from_route_id` int(11) DEFAULT NULL,
  `pending_key` tinyint(4) GENERATED ALWAYS AS (if(`status` = 'pending',if(`type` = 'pickup',1,2),NULL)) VIRTUAL,
  PRIMARY KEY (`id`),
  UNIQUE KEY `dev_uq_route_stop_order` (`route_id`,`stop_order`),
  UNIQUE KEY `dev_uq_route_stop_pending_shipment` (`shipment_id`,`pending_key`),
  KEY `dev_fk_route_stop_pickup_point_id` (`pickup_point_id`),
  KEY `dev_fk_route_stop_reassigned_from_route_id` (`reassigned_from_route_id`),
  CONSTRAINT `dev_fk_route_stop_pickup_point_id` FOREIGN KEY (`pickup_point_id`) REFERENCES `dev_pickup_point` (`id`),
  CONSTRAINT `dev_fk_route_stop_reassigned_from_route_id` FOREIGN KEY (`reassigned_from_route_id`) REFERENCES `dev_route` (`id`) ON DELETE SET NULL,
  CONSTRAINT `dev_fk_route_stop_route_id` FOREIGN KEY (`route_id`) REFERENCES `dev_route` (`id`) ON DELETE CASCADE,
  CONSTRAINT `dev_fk_route_stop_shipment_id` FOREIGN KEY (`shipment_id`) REFERENCES `dev_shipment` (`id`),
  CONSTRAINT `dev_route_stop_chk1` CHECK (`type` in ('delivery','pickup') and `shipment_id` is not null or `type` = 'pickup_point' and `pickup_point_id` is not null),
  CONSTRAINT `dev_route_stop_chk2` CHECK (`failure_reason` is null or `status` = 'failed'),
  CONSTRAINT `dev_route_stop_chk3` CHECK (`status` <> 'pending' or `actual_time` is null)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Table structure for table `dev_sales_agreement`
--

/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `dev_sales_agreement` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `collaborator_id` int(11) NOT NULL,
  `status` enum('negotiating','agreed','rejected','suspended','terminated') NOT NULL DEFAULT 'negotiating',
  `accepted_sequence` int(11) DEFAULT NULL,
  `end_date` date DEFAULT NULL,
  `contract_document_id` int(11) DEFAULT NULL,
  `negotiated_by` int(11) DEFAULT NULL,
  `status_reason` varchar(255) DEFAULT NULL,
  `created_at` datetime NOT NULL DEFAULT current_timestamp(),
  `updated_at` datetime NOT NULL DEFAULT current_timestamp() ON UPDATE current_timestamp(),
  `current_key` tinyint(4) GENERATED ALWAYS AS (case when `status` = 'negotiating' then 1 when `status` in ('agreed','suspended') then 2 end) VIRTUAL,
  `row_version` int(11) NOT NULL DEFAULT 0,
  PRIMARY KEY (`id`),
  UNIQUE KEY `dev_uq_sales_agreement_current` (`collaborator_id`,`current_key`),
  KEY `dev_fk_sales_agreement_contract_document_id` (`contract_document_id`),
  KEY `dev_fk_sales_agreement_negotiated_by` (`negotiated_by`),
  KEY `dev_fk_sales_agreement_accepted_step` (`id`,`accepted_sequence`),
  CONSTRAINT `dev_fk_sales_agreement_accepted_step` FOREIGN KEY (`id`, `accepted_sequence`) REFERENCES `dev_sales_negotiation_step` (`agreement_id`, `sequence`),
  CONSTRAINT `dev_fk_sales_agreement_collaborator_id` FOREIGN KEY (`collaborator_id`) REFERENCES `dev_collaborator` (`id`),
  CONSTRAINT `dev_fk_sales_agreement_contract_document_id` FOREIGN KEY (`contract_document_id`) REFERENCES `dev_document` (`id`),
  CONSTRAINT `dev_fk_sales_agreement_negotiated_by` FOREIGN KEY (`negotiated_by`) REFERENCES `dev_app_user` (`id`),
  CONSTRAINT `dev_sales_agreement_chk1` CHECK (`status` in ('negotiating','rejected') = (`accepted_sequence` is null)),
  CONSTRAINT `dev_sales_agreement_chk2` CHECK (`status` in ('negotiating','rejected') or `contract_document_id` is not null and `negotiated_by` is not null),
  CONSTRAINT `dev_sales_agreement_chk3` CHECK (`status` not in ('rejected','suspended','terminated') or `status_reason` is not null),
  CONSTRAINT `dev_sales_agreement_chk4` CHECK (`status` <> 'terminated' or `end_date` is not null)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
/*!40101 SET character_set_client = @saved_cs_client */;
/*!50003 SET @saved_cs_client      = @@character_set_client */ ;
/*!50003 SET @saved_cs_results     = @@character_set_results */ ;
/*!50003 SET @saved_col_connection = @@collation_connection */ ;
/*!50003 SET character_set_client  = utf8mb4 */ ;
/*!50003 SET character_set_results = utf8mb4 */ ;
/*!50003 SET collation_connection  = utf8mb4_uca1400_ai_ci */ ;
/*!50003 SET @saved_sql_mode       = @@sql_mode */ ;
/*!50003 SET sql_mode              = 'STRICT_TRANS_TABLES,ERROR_FOR_DIVISION_BY_ZERO,NO_AUTO_CREATE_USER,NO_ENGINE_SUBSTITUTION' */ ;
DELIMITER ;;
/*!50003 CREATE*/ /*!50003 TRIGGER dev_trg_sales_agreement_terms_update BEFORE UPDATE ON dev_sales_agreement
FOR EACH ROW
BEGIN
  IF NEW.collaborator_id <> OLD.collaborator_id
     OR (OLD.accepted_sequence IS NOT NULL AND NOT (NEW.accepted_sequence <=> OLD.accepted_sequence)) THEN
    SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT = 'The terms of an agreement cannot change: negotiate another one';
  END IF;
END
*/;;
DELIMITER ;
/*!50003 SET sql_mode              = @saved_sql_mode */ ;
/*!50003 SET character_set_client  = @saved_cs_client */ ;
/*!50003 SET character_set_results = @saved_cs_results */ ;
/*!50003 SET collation_connection  = @saved_col_connection */ ;

--
-- Table structure for table `dev_sales_negotiation_step`
--

/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `dev_sales_negotiation_step` (
  `agreement_id` int(11) NOT NULL,
  `sequence` int(11) NOT NULL,
  `proposed_by` enum('amason','collaborator') NOT NULL,
  `commission_pct` decimal(5,2) NOT NULL,
  `payout_day` tinyint(4) NOT NULL,
  `start_date` date NOT NULL,
  `comment` varchar(500) DEFAULT NULL,
  `recorded_by` int(11) DEFAULT NULL,
  `created_at` datetime NOT NULL DEFAULT current_timestamp(),
  PRIMARY KEY (`agreement_id`,`sequence`),
  KEY `dev_fk_sales_negotiation_step_recorded_by` (`recorded_by`),
  CONSTRAINT `dev_fk_sales_negotiation_step_agreement_id` FOREIGN KEY (`agreement_id`) REFERENCES `dev_sales_agreement` (`id`),
  CONSTRAINT `dev_fk_sales_negotiation_step_recorded_by` FOREIGN KEY (`recorded_by`) REFERENCES `dev_app_user` (`id`) ON DELETE SET NULL,
  CONSTRAINT `dev_sales_negotiation_step_chk1` CHECK (`sequence` > 0),
  CONSTRAINT `dev_sales_negotiation_step_chk2` CHECK (`commission_pct` between 0 and 100),
  CONSTRAINT `dev_sales_negotiation_step_chk3` CHECK (`payout_day` between 1 and 31)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
/*!40101 SET character_set_client = @saved_cs_client */;
/*!50003 SET @saved_cs_client      = @@character_set_client */ ;
/*!50003 SET @saved_cs_results     = @@character_set_results */ ;
/*!50003 SET @saved_col_connection = @@collation_connection */ ;
/*!50003 SET character_set_client  = utf8mb4 */ ;
/*!50003 SET character_set_results = utf8mb4 */ ;
/*!50003 SET collation_connection  = utf8mb4_uca1400_ai_ci */ ;
/*!50003 SET @saved_sql_mode       = @@sql_mode */ ;
/*!50003 SET sql_mode              = 'STRICT_TRANS_TABLES,ERROR_FOR_DIVISION_BY_ZERO,NO_AUTO_CREATE_USER,NO_ENGINE_SUBSTITUTION' */ ;
DELIMITER ;;
/*!50003 CREATE*/ /*!50003 TRIGGER dev_trg_sales_negotiation_step_insert BEFORE INSERT ON dev_sales_negotiation_step
FOR EACH ROW
BEGIN
  DECLARE v_status VARCHAR(20);
  SELECT status INTO v_status FROM dev_sales_agreement WHERE id = NEW.agreement_id LOCK IN SHARE MODE;
  IF v_status <> 'negotiating' THEN
    SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT = 'This agreement is not being negotiated';
  END IF;
END
*/;;
DELIMITER ;
/*!50003 SET sql_mode              = @saved_sql_mode */ ;
/*!50003 SET character_set_client  = @saved_cs_client */ ;
/*!50003 SET character_set_results = @saved_cs_results */ ;
/*!50003 SET collation_connection  = @saved_col_connection */ ;
/*!50003 SET @saved_cs_client      = @@character_set_client */ ;
/*!50003 SET @saved_cs_results     = @@character_set_results */ ;
/*!50003 SET @saved_col_connection = @@collation_connection */ ;
/*!50003 SET character_set_client  = utf8mb4 */ ;
/*!50003 SET character_set_results = utf8mb4 */ ;
/*!50003 SET collation_connection  = utf8mb4_uca1400_ai_ci */ ;
/*!50003 SET @saved_sql_mode       = @@sql_mode */ ;
/*!50003 SET sql_mode              = 'STRICT_TRANS_TABLES,ERROR_FOR_DIVISION_BY_ZERO,NO_AUTO_CREATE_USER,NO_ENGINE_SUBSTITUTION' */ ;
DELIMITER ;;
/*!50003 CREATE*/ /*!50003 TRIGGER dev_trg_sales_negotiation_step_update BEFORE UPDATE ON dev_sales_negotiation_step
FOR EACH ROW
BEGIN
  SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT = 'A proposal cannot change: add another one';
END
*/;;
DELIMITER ;
/*!50003 SET sql_mode              = @saved_sql_mode */ ;
/*!50003 SET character_set_client  = @saved_cs_client */ ;
/*!50003 SET character_set_results = @saved_cs_results */ ;
/*!50003 SET collation_connection  = @saved_col_connection */ ;

--
-- Table structure for table `dev_screen`
--

/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `dev_screen` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `app` enum('common','management','public','store','driver','manual') NOT NULL,
  `code` varchar(60) NOT NULL,
  `description` varchar(255) DEFAULT NULL,
  PRIMARY KEY (`id`),
  UNIQUE KEY `dev_uq_screen_code` (`app`,`code`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Table structure for table `dev_seller_payout`
--

/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `dev_seller_payout` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `collaborator_id` int(11) NOT NULL,
  `created_at` datetime NOT NULL DEFAULT current_timestamp(),
  `paid_at` datetime DEFAULT NULL,
  `transfer_reference` varchar(40) DEFAULT NULL,
  `recorded_by` int(11) DEFAULT NULL,
  PRIMARY KEY (`id`),
  UNIQUE KEY `dev_uq_seller_payout_transfer_reference` (`transfer_reference`),
  KEY `dev_fk_seller_payout_collaborator_id` (`collaborator_id`),
  KEY `dev_fk_seller_payout_recorded_by` (`recorded_by`),
  CONSTRAINT `dev_fk_seller_payout_collaborator_id` FOREIGN KEY (`collaborator_id`) REFERENCES `dev_collaborator` (`id`),
  CONSTRAINT `dev_fk_seller_payout_recorded_by` FOREIGN KEY (`recorded_by`) REFERENCES `dev_app_user` (`id`),
  CONSTRAINT `dev_seller_payout_chk1` CHECK (`paid_at` is null = (`transfer_reference` is null) and `paid_at` is null = (`recorded_by` is null))
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
/*!40101 SET character_set_client = @saved_cs_client */;
/*!50003 SET @saved_cs_client      = @@character_set_client */ ;
/*!50003 SET @saved_cs_results     = @@character_set_results */ ;
/*!50003 SET @saved_col_connection = @@collation_connection */ ;
/*!50003 SET character_set_client  = utf8mb4 */ ;
/*!50003 SET character_set_results = utf8mb4 */ ;
/*!50003 SET collation_connection  = utf8mb4_uca1400_ai_ci */ ;
/*!50003 SET @saved_sql_mode       = @@sql_mode */ ;
/*!50003 SET sql_mode              = 'STRICT_TRANS_TABLES,ERROR_FOR_DIVISION_BY_ZERO,NO_AUTO_CREATE_USER,NO_ENGINE_SUBSTITUTION' */ ;
DELIMITER ;;
/*!50003 CREATE*/ /*!50003 TRIGGER dev_trg_seller_payout_insert BEFORE INSERT ON dev_seller_payout
FOR EACH ROW
BEGIN
  IF NEW.paid_at IS NOT NULL THEN
    SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT = 'Add the sales before paying the payout';
  END IF;
END
*/;;
DELIMITER ;
/*!50003 SET sql_mode              = @saved_sql_mode */ ;
/*!50003 SET character_set_client  = @saved_cs_client */ ;
/*!50003 SET character_set_results = @saved_cs_results */ ;
/*!50003 SET collation_connection  = @saved_col_connection */ ;
/*!50003 SET @saved_cs_client      = @@character_set_client */ ;
/*!50003 SET @saved_cs_results     = @@character_set_results */ ;
/*!50003 SET @saved_col_connection = @@collation_connection */ ;
/*!50003 SET character_set_client  = utf8mb4 */ ;
/*!50003 SET character_set_results = utf8mb4 */ ;
/*!50003 SET collation_connection  = utf8mb4_uca1400_ai_ci */ ;
/*!50003 SET @saved_sql_mode       = @@sql_mode */ ;
/*!50003 SET sql_mode              = 'STRICT_TRANS_TABLES,ERROR_FOR_DIVISION_BY_ZERO,NO_AUTO_CREATE_USER,NO_ENGINE_SUBSTITUTION' */ ;
DELIMITER ;;
/*!50003 CREATE*/ /*!50003 TRIGGER dev_trg_seller_payout_update BEFORE UPDATE ON dev_seller_payout
FOR EACH ROW
BEGIN
  IF OLD.paid_at IS NOT NULL THEN
    SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT = 'This payout is already paid';
  END IF;
  IF NEW.collaborator_id <> OLD.collaborator_id THEN
    SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT = 'The seller of a payout cannot change';
  END IF;
  IF NEW.paid_at IS NOT NULL
     AND NOT EXISTS (SELECT 1 FROM dev_order_line WHERE payout_id = OLD.id LOCK IN SHARE MODE) THEN
    SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT = 'This payout has no sales';
  END IF;
END
*/;;
DELIMITER ;
/*!50003 SET sql_mode              = @saved_sql_mode */ ;
/*!50003 SET character_set_client  = @saved_cs_client */ ;
/*!50003 SET character_set_results = @saved_cs_results */ ;
/*!50003 SET collation_connection  = @saved_col_connection */ ;

--
-- Table structure for table `dev_setting`
--

/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `dev_setting` (
  `setting_key` varchar(80) NOT NULL,
  `setting_value` varchar(500) NOT NULL,
  `description` varchar(255) DEFAULT NULL,
  `updated_by` int(11) DEFAULT NULL,
  `updated_at` datetime NOT NULL DEFAULT current_timestamp() ON UPDATE current_timestamp(),
  PRIMARY KEY (`setting_key`),
  KEY `dev_fk_setting_updated_by` (`updated_by`),
  CONSTRAINT `dev_fk_setting_updated_by` FOREIGN KEY (`updated_by`) REFERENCES `dev_app_user` (`id`) ON DELETE SET NULL
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Table structure for table `dev_shipment`
--

/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `dev_shipment` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `tracking_code` varchar(20) NOT NULL,
  `qr_code` varchar(64) NOT NULL,
  `customer_id` int(11) NOT NULL,
  `order_id` int(11) DEFAULT NULL,
  `original_shipment_id` int(11) DEFAULT NULL,
  `is_return` tinyint(1) GENERATED ALWAYS AS (`original_shipment_id` is not null) VIRTUAL,
  `rate_id` int(11) NOT NULL,
  `sender_name` varchar(150) NOT NULL,
  `sender_address` varchar(200) NOT NULL,
  `recipient_name` varchar(150) NOT NULL,
  `recipient_email` varchar(150) DEFAULT NULL,
  `recipient_phone` varchar(20) DEFAULT NULL,
  `recipient_address` varchar(200) NOT NULL,
  `recipient_postal_code` char(5) NOT NULL,
  `recipient_city` varchar(80) NOT NULL,
  `destination_latitude` decimal(9,6) DEFAULT NULL,
  `destination_longitude` decimal(9,6) DEFAULT NULL,
  `pickup_point_id` int(11) DEFAULT NULL,
  `sector_id` int(11) DEFAULT NULL,
  `suggested_vehicle_id` int(11) DEFAULT NULL,
  `weight_g` int(11) NOT NULL,
  `length_cm` smallint(6) DEFAULT NULL,
  `width_cm` smallint(6) DEFAULT NULL,
  `height_cm` smallint(6) DEFAULT NULL,
  `amount_cents` int(11) NOT NULL,
  `declared_value_cents` int(11) DEFAULT NULL,
  `pin_hash` varchar(255) DEFAULT NULL,
  `created_by` int(11) DEFAULT NULL,
  `created_at` datetime NOT NULL DEFAULT current_timestamp(),
  `updated_at` datetime NOT NULL DEFAULT current_timestamp() ON UPDATE current_timestamp(),
  `row_version` int(11) NOT NULL DEFAULT 0,
  PRIMARY KEY (`id`),
  UNIQUE KEY `dev_uq_shipment_tracking_code` (`tracking_code`),
  UNIQUE KEY `dev_uq_shipment_qr_code` (`qr_code`),
  UNIQUE KEY `dev_uq_shipment_id_customer` (`id`,`customer_id`),
  KEY `dev_fk_shipment_customer_id` (`customer_id`),
  KEY `dev_fk_shipment_rate_id` (`rate_id`),
  KEY `dev_fk_shipment_pickup_point_id` (`pickup_point_id`),
  KEY `dev_fk_shipment_sector_id` (`sector_id`),
  KEY `dev_fk_shipment_suggested_vehicle_id` (`suggested_vehicle_id`),
  KEY `dev_fk_shipment_created_by` (`created_by`),
  KEY `dev_fk_shipment_order_customer` (`order_id`,`customer_id`),
  KEY `dev_fk_shipment_original_customer` (`original_shipment_id`,`customer_id`),
  CONSTRAINT `dev_fk_shipment_created_by` FOREIGN KEY (`created_by`) REFERENCES `dev_app_user` (`id`) ON DELETE SET NULL,
  CONSTRAINT `dev_fk_shipment_customer_id` FOREIGN KEY (`customer_id`) REFERENCES `dev_customer` (`id`),
  CONSTRAINT `dev_fk_shipment_order_customer` FOREIGN KEY (`order_id`, `customer_id`) REFERENCES `dev_customer_order` (`id`, `customer_id`),
  CONSTRAINT `dev_fk_shipment_original_customer` FOREIGN KEY (`original_shipment_id`, `customer_id`) REFERENCES `dev_shipment` (`id`, `customer_id`),
  CONSTRAINT `dev_fk_shipment_pickup_point_id` FOREIGN KEY (`pickup_point_id`) REFERENCES `dev_pickup_point` (`id`) ON DELETE SET NULL,
  CONSTRAINT `dev_fk_shipment_rate_id` FOREIGN KEY (`rate_id`) REFERENCES `dev_rate` (`id`),
  CONSTRAINT `dev_fk_shipment_sector_id` FOREIGN KEY (`sector_id`) REFERENCES `dev_warehouse_sector` (`id`) ON DELETE SET NULL,
  CONSTRAINT `dev_fk_shipment_suggested_vehicle_id` FOREIGN KEY (`suggested_vehicle_id`) REFERENCES `dev_vehicle` (`id`) ON DELETE SET NULL,
  CONSTRAINT `dev_shipment_chk1` CHECK (`weight_g` > 0),
  CONSTRAINT `dev_shipment_chk2` CHECK (`amount_cents` >= 0),
  CONSTRAINT `dev_shipment_chk3` CHECK (`destination_latitude` is null = (`destination_longitude` is null) and (`destination_latitude` is null or `destination_latitude` between -90 and 90 and `destination_longitude` between -180 and 180)),
  CONSTRAINT `dev_shipment_chk4` CHECK (`recipient_postal_code` regexp '^[0-9]{5}$')
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
/*!40101 SET character_set_client = @saved_cs_client */;
/*!50003 SET @saved_cs_client      = @@character_set_client */ ;
/*!50003 SET @saved_cs_results     = @@character_set_results */ ;
/*!50003 SET @saved_col_connection = @@collation_connection */ ;
/*!50003 SET character_set_client  = utf8mb4 */ ;
/*!50003 SET character_set_results = utf8mb4 */ ;
/*!50003 SET collation_connection  = utf8mb4_uca1400_ai_ci */ ;
/*!50003 SET @saved_sql_mode       = @@sql_mode */ ;
/*!50003 SET sql_mode              = 'STRICT_TRANS_TABLES,ERROR_FOR_DIVISION_BY_ZERO,NO_AUTO_CREATE_USER,NO_ENGINE_SUBSTITUTION' */ ;
DELIMITER ;;
/*!50003 CREATE*/ /*!50003 TRIGGER dev_trg_shipment_sector_insert BEFORE INSERT ON dev_shipment
FOR EACH ROW
BEGIN
  DECLARE v_capacity INT;
  DECLARE v_used INT;
  IF NEW.sector_id IS NOT NULL THEN
    SELECT capacity INTO v_capacity FROM dev_warehouse_sector WHERE id = NEW.sector_id FOR UPDATE;
    SELECT COUNT(*) INTO v_used FROM dev_shipment WHERE sector_id = NEW.sector_id LOCK IN SHARE MODE;
    IF v_used >= v_capacity THEN
      SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT = 'The warehouse sector is full';
    END IF;
  END IF;
END
*/;;
DELIMITER ;
/*!50003 SET sql_mode              = @saved_sql_mode */ ;
/*!50003 SET character_set_client  = @saved_cs_client */ ;
/*!50003 SET character_set_results = @saved_cs_results */ ;
/*!50003 SET collation_connection  = @saved_col_connection */ ;
/*!50003 SET @saved_cs_client      = @@character_set_client */ ;
/*!50003 SET @saved_cs_results     = @@character_set_results */ ;
/*!50003 SET @saved_col_connection = @@collation_connection */ ;
/*!50003 SET character_set_client  = utf8mb4 */ ;
/*!50003 SET character_set_results = utf8mb4 */ ;
/*!50003 SET collation_connection  = utf8mb4_uca1400_ai_ci */ ;
/*!50003 SET @saved_sql_mode       = @@sql_mode */ ;
/*!50003 SET sql_mode              = 'STRICT_TRANS_TABLES,ERROR_FOR_DIVISION_BY_ZERO,NO_AUTO_CREATE_USER,NO_ENGINE_SUBSTITUTION' */ ;
DELIMITER ;;
/*!50003 CREATE*/ /*!50003 TRIGGER dev_trg_shipment_sector_update BEFORE UPDATE ON dev_shipment
FOR EACH ROW
BEGIN
  DECLARE v_capacity INT;
  DECLARE v_used INT;
  IF NEW.sector_id IS NOT NULL AND NOT (NEW.sector_id <=> OLD.sector_id) THEN
    SELECT capacity INTO v_capacity FROM dev_warehouse_sector WHERE id = NEW.sector_id FOR UPDATE;
    SELECT COUNT(*) INTO v_used FROM dev_shipment WHERE sector_id = NEW.sector_id LOCK IN SHARE MODE;
    IF v_used >= v_capacity THEN
      SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT = 'The warehouse sector is full';
    END IF;
  END IF;
END
*/;;
DELIMITER ;
/*!50003 SET sql_mode              = @saved_sql_mode */ ;
/*!50003 SET character_set_client  = @saved_cs_client */ ;
/*!50003 SET character_set_results = @saved_cs_results */ ;
/*!50003 SET collation_connection  = @saved_col_connection */ ;

--
-- Table structure for table `dev_shipment_status_history`
--

/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `dev_shipment_status_history` (
  `id` bigint(20) NOT NULL AUTO_INCREMENT,
  `shipment_id` int(11) NOT NULL,
  `sequence` int(11) NOT NULL,
  `status` enum('registered','paid','in_warehouse','assigned','out_for_delivery','at_pickup_point','delivered','cancelled','incident') NOT NULL,
  `user_id` int(11) DEFAULT NULL,
  `latitude` decimal(9,6) DEFAULT NULL,
  `longitude` decimal(9,6) DEFAULT NULL,
  `comment` varchar(255) DEFAULT NULL,
  `changed_at` datetime NOT NULL DEFAULT current_timestamp(),
  PRIMARY KEY (`id`),
  UNIQUE KEY `dev_uq_shipment_status_history_sequence` (`shipment_id`,`sequence`),
  KEY `dev_idx_shipment_status_history_time` (`shipment_id`,`changed_at`),
  KEY `dev_fk_shipment_status_history_user_id` (`user_id`),
  CONSTRAINT `dev_fk_shipment_status_history_shipment_id` FOREIGN KEY (`shipment_id`) REFERENCES `dev_shipment` (`id`),
  CONSTRAINT `dev_fk_shipment_status_history_user_id` FOREIGN KEY (`user_id`) REFERENCES `dev_app_user` (`id`) ON DELETE SET NULL,
  CONSTRAINT `dev_shipment_status_history_chk1` CHECK (`sequence` > 0),
  CONSTRAINT `dev_shipment_status_history_chk2` CHECK (`latitude` is null = (`longitude` is null) and (`latitude` is null or `latitude` between -90 and 90 and `longitude` between -180 and 180))
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
/*!40101 SET character_set_client = @saved_cs_client */;
/*!50003 SET @saved_cs_client      = @@character_set_client */ ;
/*!50003 SET @saved_cs_results     = @@character_set_results */ ;
/*!50003 SET @saved_col_connection = @@collation_connection */ ;
/*!50003 SET character_set_client  = utf8mb4 */ ;
/*!50003 SET character_set_results = utf8mb4 */ ;
/*!50003 SET collation_connection  = utf8mb4_uca1400_ai_ci */ ;
/*!50003 SET @saved_sql_mode       = @@sql_mode */ ;
/*!50003 SET sql_mode              = 'STRICT_TRANS_TABLES,ERROR_FOR_DIVISION_BY_ZERO,NO_AUTO_CREATE_USER,NO_ENGINE_SUBSTITUTION' */ ;
DELIMITER ;;
/*!50003 CREATE*/ /*!50003 TRIGGER dev_trg_shipment_status_history_sector_insert AFTER INSERT ON dev_shipment_status_history
FOR EACH ROW
BEGIN
  IF NEW.status IN ('out_for_delivery', 'at_pickup_point', 'delivered', 'cancelled') THEN
    UPDATE dev_shipment SET sector_id = NULL WHERE id = NEW.shipment_id AND sector_id IS NOT NULL;
  END IF;
END
*/;;
DELIMITER ;
/*!50003 SET sql_mode              = @saved_sql_mode */ ;
/*!50003 SET character_set_client  = @saved_cs_client */ ;
/*!50003 SET character_set_results = @saved_cs_results */ ;
/*!50003 SET collation_connection  = @saved_col_connection */ ;

--
-- Table structure for table `dev_supplier`
--

/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `dev_supplier` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `tax_id` varchar(15) NOT NULL,
  `name` varchar(150) NOT NULL,
  `email` varchar(150) DEFAULT NULL,
  `phone` varchar(20) DEFAULT NULL,
  `address` varchar(200) DEFAULT NULL,
  `active` tinyint(1) NOT NULL DEFAULT 1,
  `created_at` datetime NOT NULL DEFAULT current_timestamp(),
  `updated_at` datetime NOT NULL DEFAULT current_timestamp() ON UPDATE current_timestamp(),
  `row_version` int(11) NOT NULL DEFAULT 0,
  PRIMARY KEY (`id`),
  UNIQUE KEY `dev_uq_supplier_tax_id` (`tax_id`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Table structure for table `dev_text`
--

/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `dev_text` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `screen_id` int(11) NOT NULL,
  `text_key` varchar(100) NOT NULL,
  `description` varchar(255) DEFAULT NULL,
  PRIMARY KEY (`id`),
  UNIQUE KEY `dev_uq_text_key` (`screen_id`,`text_key`),
  CONSTRAINT `dev_fk_text_screen_id` FOREIGN KEY (`screen_id`) REFERENCES `dev_screen` (`id`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Table structure for table `dev_text_translation`
--

/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `dev_text_translation` (
  `text_id` int(11) NOT NULL,
  `language_code` char(2) NOT NULL,
  `content` text NOT NULL,
  `updated_by` int(11) DEFAULT NULL,
  `updated_at` datetime NOT NULL DEFAULT current_timestamp() ON UPDATE current_timestamp(),
  `row_version` int(11) NOT NULL DEFAULT 0,
  PRIMARY KEY (`text_id`,`language_code`),
  KEY `dev_fk_text_translation_language_code` (`language_code`),
  KEY `dev_fk_text_translation_updated_by` (`updated_by`),
  CONSTRAINT `dev_fk_text_translation_language_code` FOREIGN KEY (`language_code`) REFERENCES `dev_language` (`code`),
  CONSTRAINT `dev_fk_text_translation_text_id` FOREIGN KEY (`text_id`) REFERENCES `dev_text` (`id`) ON DELETE CASCADE,
  CONSTRAINT `dev_fk_text_translation_updated_by` FOREIGN KEY (`updated_by`) REFERENCES `dev_app_user` (`id`) ON DELETE SET NULL,
  CONSTRAINT `dev_text_translation_chk1` CHECK (`content` <> '')
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Table structure for table `dev_user_role`
--

/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `dev_user_role` (
  `user_id` int(11) NOT NULL,
  `role_id` int(11) NOT NULL,
  `assigned_by` int(11) NOT NULL,
  `assigned_at` datetime NOT NULL DEFAULT current_timestamp(),
  PRIMARY KEY (`user_id`,`role_id`),
  KEY `dev_fk_user_role_role_id` (`role_id`),
  KEY `dev_fk_user_role_assigned_by` (`assigned_by`),
  CONSTRAINT `dev_fk_user_role_assigned_by` FOREIGN KEY (`assigned_by`) REFERENCES `dev_app_user` (`id`),
  CONSTRAINT `dev_fk_user_role_role_id` FOREIGN KEY (`role_id`) REFERENCES `dev_role` (`id`) ON DELETE CASCADE,
  CONSTRAINT `dev_fk_user_role_user_id` FOREIGN KEY (`user_id`) REFERENCES `dev_app_user` (`id`) ON DELETE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Temporary table structure for view `dev_v_collaborator`
--

SET @saved_cs_client     = @@character_set_client;
SET character_set_client = utf8mb4;
/*!50001 CREATE VIEW `dev_v_collaborator` AS SELECT
 NULL AS `id`,
 NULL AS `type`,
 NULL AS `tax_id`,
 NULL AS `legal_name`,
 NULL AS `trade_name`,
 NULL AS `email`,
 NULL AS `phone`,
 NULL AS `address`,
 NULL AS `postal_code`,
 NULL AS `city`,
 NULL AS `iban`,
 NULL AS `user_id`,
 NULL AS `active`,
 NULL AS `created_at`,
 NULL AS `updated_at`,
 NULL AS `row_version`,
 NULL AS `is_driver`,
 NULL AS `is_pickup_point`,
 NULL AS `is_seller` */;
SET character_set_client = @saved_cs_client;

--
-- Temporary table structure for view `dev_v_customer`
--

SET @saved_cs_client     = @@character_set_client;
SET character_set_client = utf8mb4;
/*!50001 CREATE VIEW `dev_v_customer` AS SELECT
 NULL AS `id`,
 NULL AS `type`,
 NULL AS `tax_id`,
 NULL AS `name`,
 NULL AS `email`,
 NULL AS `phone`,
 NULL AS `address`,
 NULL AS `postal_code`,
 NULL AS `city`,
 NULL AS `latitude`,
 NULL AS `longitude`,
 NULL AS `billing_mode`,
 NULL AS `billing_day`,
 NULL AS `max_installments`,
 NULL AS `user_id`,
 NULL AS `active`,
 NULL AS `created_at`,
 NULL AS `updated_at`,
 NULL AS `row_version`,
 NULL AS `province` */;
SET character_set_client = @saved_cs_client;

--
-- Temporary table structure for view `dev_v_customer_order`
--

SET @saved_cs_client     = @@character_set_client;
SET character_set_client = utf8mb4;
/*!50001 CREATE VIEW `dev_v_customer_order` AS SELECT
 NULL AS `id`,
 NULL AS `number`,
 NULL AS `customer_id`,
 NULL AS `order_date`,
 NULL AS `channel`,
 NULL AS `status`,
 NULL AS `handled_by`,
 NULL AS `notes`,
 NULL AS `created_at`,
 NULL AS `updated_at`,
 NULL AS `row_version`,
 NULL AS `base_cents`,
 NULL AS `tax_cents`,
 NULL AS `total_cents` */;
SET character_set_client = @saved_cs_client;

--
-- Temporary table structure for view `dev_v_delivery`
--

SET @saved_cs_client     = @@character_set_client;
SET character_set_client = utf8mb4;
/*!50001 CREATE VIEW `dev_v_delivery` AS SELECT
 NULL AS `id`,
 NULL AS `shipment_id`,
 NULL AS `driver_id`,
 NULL AS `pickup_point_id`,
 NULL AS `receiver_name`,
 NULL AS `receiver_id_number`,
 NULL AS `id_number_valid`,
 NULL AS `signature_path`,
 NULL AS `pin_verified`,
 NULL AS `delivered_at`,
 NULL AS `latitude`,
 NULL AS `longitude`,
 NULL AS `recorded_by` */;
SET character_set_client = @saved_cs_client;

--
-- Temporary table structure for view `dev_v_image`
--

SET @saved_cs_client     = @@character_set_client;
SET character_set_client = utf8mb4;
/*!50001 CREATE VIEW `dev_v_image` AS SELECT
 NULL AS `id`,
 NULL AS `app`,
 NULL AS `screen`,
 NULL AS `image_key`,
 NULL AS `language_code`,
 NULL AS `file_id`,
 NULL AS `alt_text`,
 NULL AS `is_fallback` */;
SET character_set_client = @saved_cs_client;

--
-- Temporary table structure for view `dev_v_invoice`
--

SET @saved_cs_client     = @@character_set_client;
SET character_set_client = utf8mb4;
/*!50001 CREATE VIEW `dev_v_invoice` AS SELECT
 NULL AS `id`,
 NULL AS `number`,
 NULL AS `customer_id`,
 NULL AS `issue_date`,
 NULL AS `due_date`,
 NULL AS `base_cents`,
 NULL AS `tax_cents`,
 NULL AS `total_cents`,
 NULL AS `installments`,
 NULL AS `voided`,
 NULL AS `issued_by`,
 NULL AS `created_at`,
 NULL AS `status` */;
SET character_set_client = @saved_cs_client;

--
-- Temporary table structure for view `dev_v_message`
--

SET @saved_cs_client     = @@character_set_client;
SET character_set_client = utf8mb4;
/*!50001 CREATE VIEW `dev_v_message` AS SELECT
 NULL AS `id`,
 NULL AS `sender_id`,
 NULL AS `reply_to_id`,
 NULL AS `subject`,
 NULL AS `body`,
 NULL AS `status`,
 NULL AS `sent_at`,
 NULL AS `created_at`,
 NULL AS `type` */;
SET character_set_client = @saved_cs_client;

--
-- Temporary table structure for view `dev_v_order_line`
--

SET @saved_cs_client     = @@character_set_client;
SET character_set_client = utf8mb4;
/*!50001 CREATE VIEW `dev_v_order_line` AS SELECT
 NULL AS `id`,
 NULL AS `order_id`,
 NULL AS `product_id`,
 NULL AS `quantity`,
 NULL AS `unit_price_cents`,
 NULL AS `vat_rate`,
 NULL AS `agreement_id`,
 NULL AS `payout_id`,
 NULL AS `collaborator_id`,
 NULL AS `commission_pct` */;
SET character_set_client = @saved_cs_client;

--
-- Temporary table structure for view `dev_v_route`
--

SET @saved_cs_client     = @@character_set_client;
SET character_set_client = utf8mb4;
/*!50001 CREATE VIEW `dev_v_route` AS SELECT
 NULL AS `id`,
 NULL AS `assignment_id`,
 NULL AS `status`,
 NULL AS `deviation_threshold_m`,
 NULL AS `route_geometry`,
 NULL AS `confirmed_by`,
 NULL AS `confirmed_at`,
 NULL AS `started_at`,
 NULL AS `finished_at`,
 NULL AS `open_key`,
 NULL AS `row_version`,
 NULL AS `route_date`,
 NULL AS `vehicle_id`,
 NULL AS `driver_id` */;
SET character_set_client = @saved_cs_client;

--
-- Temporary table structure for view `dev_v_sales_agreement`
--

SET @saved_cs_client     = @@character_set_client;
SET character_set_client = utf8mb4;
/*!50001 CREATE VIEW `dev_v_sales_agreement` AS SELECT
 NULL AS `id`,
 NULL AS `collaborator_id`,
 NULL AS `status`,
 NULL AS `accepted_sequence`,
 NULL AS `end_date`,
 NULL AS `contract_document_id`,
 NULL AS `negotiated_by`,
 NULL AS `status_reason`,
 NULL AS `created_at`,
 NULL AS `updated_at`,
 NULL AS `current_key`,
 NULL AS `row_version`,
 NULL AS `terms_sequence`,
 NULL AS `commission_pct`,
 NULL AS `payout_day`,
 NULL AS `start_date`,
 NULL AS `in_force` */;
SET character_set_client = @saved_cs_client;

--
-- Temporary table structure for view `dev_v_seller_payout`
--

SET @saved_cs_client     = @@character_set_client;
SET character_set_client = utf8mb4;
/*!50001 CREATE VIEW `dev_v_seller_payout` AS SELECT
 NULL AS `id`,
 NULL AS `collaborator_id`,
 NULL AS `created_at`,
 NULL AS `paid_at`,
 NULL AS `transfer_reference`,
 NULL AS `recorded_by`,
 NULL AS `sales_cents`,
 NULL AS `commission_cents`,
 NULL AS `amount_cents` */;
SET character_set_client = @saved_cs_client;

--
-- Temporary table structure for view `dev_v_shipment`
--

SET @saved_cs_client     = @@character_set_client;
SET character_set_client = utf8mb4;
/*!50001 CREATE VIEW `dev_v_shipment` AS SELECT
 NULL AS `id`,
 NULL AS `tracking_code`,
 NULL AS `qr_code`,
 NULL AS `customer_id`,
 NULL AS `order_id`,
 NULL AS `original_shipment_id`,
 NULL AS `is_return`,
 NULL AS `rate_id`,
 NULL AS `sender_name`,
 NULL AS `sender_address`,
 NULL AS `recipient_name`,
 NULL AS `recipient_email`,
 NULL AS `recipient_phone`,
 NULL AS `recipient_address`,
 NULL AS `recipient_postal_code`,
 NULL AS `recipient_city`,
 NULL AS `destination_latitude`,
 NULL AS `destination_longitude`,
 NULL AS `pickup_point_id`,
 NULL AS `sector_id`,
 NULL AS `suggested_vehicle_id`,
 NULL AS `weight_g`,
 NULL AS `length_cm`,
 NULL AS `width_cm`,
 NULL AS `height_cm`,
 NULL AS `amount_cents`,
 NULL AS `declared_value_cents`,
 NULL AS `pin_hash`,
 NULL AS `created_by`,
 NULL AS `created_at`,
 NULL AS `updated_at`,
 NULL AS `row_version`,
 NULL AS `status`,
 NULL AS `status_sequence`,
 NULL AS `status_changed_at`,
 NULL AS `estimated_time` */;
SET character_set_client = @saved_cs_client;

--
-- Temporary table structure for view `dev_v_text`
--

SET @saved_cs_client     = @@character_set_client;
SET character_set_client = utf8mb4;
/*!50001 CREATE VIEW `dev_v_text` AS SELECT
 NULL AS `id`,
 NULL AS `app`,
 NULL AS `screen`,
 NULL AS `text_key`,
 NULL AS `language_code`,
 NULL AS `content`,
 NULL AS `is_fallback` */;
SET character_set_client = @saved_cs_client;

--
-- Temporary table structure for view `dev_v_vehicle`
--

SET @saved_cs_client     = @@character_set_client;
SET character_set_client = utf8mb4;
/*!50001 CREATE VIEW `dev_v_vehicle` AS SELECT
 NULL AS `id`,
 NULL AS `plate_number`,
 NULL AS `type`,
 NULL AS `model_id`,
 NULL AS `max_load_kg`,
 NULL AS `max_volume_m3`,
 NULL AS `mileage`,
 NULL AS `inspection_date`,
 NULL AS `next_service_date`,
 NULL AS `status`,
 NULL AS `notes`,
 NULL AS `row_version`,
 NULL AS `make`,
 NULL AS `model`,
 NULL AS `required_license` */;
SET character_set_client = @saved_cs_client;

--
-- Temporary table structure for view `dev_v_vehicle_incident`
--

SET @saved_cs_client     = @@character_set_client;
SET character_set_client = utf8mb4;
/*!50001 CREATE VIEW `dev_v_vehicle_incident` AS SELECT
 NULL AS `id`,
 NULL AS `vehicle_id`,
 NULL AS `driver_id`,
 NULL AS `route_id`,
 NULL AS `type`,
 NULL AS `source`,
 NULL AS `description`,
 NULL AS `latitude`,
 NULL AS `longitude`,
 NULL AS `status`,
 NULL AS `rescue_route_id`,
 NULL AS `rescue_vehicle_id`,
 NULL AS `reported_at`,
 NULL AS `resolved_at`,
 NULL AS `row_version` */;
SET character_set_client = @saved_cs_client;

--
-- Temporary table structure for view `dev_v_vehicle_maintenance`
--

SET @saved_cs_client     = @@character_set_client;
SET character_set_client = utf8mb4;
/*!50001 CREATE VIEW `dev_v_vehicle_maintenance` AS SELECT
 NULL AS `id`,
 NULL AS `vehicle_id`,
 NULL AS `type`,
 NULL AS `incident_id`,
 NULL AS `description`,
 NULL AS `workshop`,
 NULL AS `start_date`,
 NULL AS `expected_end_date`,
 NULL AS `end_date`,
 NULL AS `mileage`,
 NULL AS `cost_cents`,
 NULL AS `document_id`,
 NULL AS `status`,
 NULL AS `recorded_by`,
 NULL AS `created_at`,
 NULL AS `row_version` */;
SET character_set_client = @saved_cs_client;

--
-- Temporary table structure for view `dev_v_vehicle_position`
--

SET @saved_cs_client     = @@character_set_client;
SET character_set_client = utf8mb4;
/*!50001 CREATE VIEW `dev_v_vehicle_position` AS SELECT
 NULL AS `id`,
 NULL AS `vehicle_id`,
 NULL AS `route_id`,
 NULL AS `latitude`,
 NULL AS `longitude`,
 NULL AS `speed_kmh`,
 NULL AS `simulated`,
 NULL AS `recorded_at` */;
SET character_set_client = @saved_cs_client;

--
-- Table structure for table `dev_vehicle`
--

/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `dev_vehicle` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `plate_number` varchar(10) NOT NULL,
  `type` enum('motorbike','van','truck') NOT NULL,
  `model_id` int(11) DEFAULT NULL,
  `max_load_kg` decimal(7,2) NOT NULL,
  `max_volume_m3` decimal(6,2) DEFAULT NULL,
  `mileage` int(11) NOT NULL DEFAULT 0,
  `inspection_date` date DEFAULT NULL,
  `next_service_date` date DEFAULT NULL,
  `status` enum('active','broken_down','in_workshop','decommissioned') NOT NULL DEFAULT 'active',
  `notes` varchar(255) DEFAULT NULL,
  `row_version` int(11) NOT NULL DEFAULT 0,
  PRIMARY KEY (`id`),
  UNIQUE KEY `dev_uq_vehicle_plate_number` (`plate_number`),
  KEY `dev_fk_vehicle_model_id` (`model_id`),
  KEY `dev_fk_vehicle_type` (`type`),
  CONSTRAINT `dev_fk_vehicle_model_id` FOREIGN KEY (`model_id`) REFERENCES `dev_vehicle_model` (`id`),
  CONSTRAINT `dev_fk_vehicle_type` FOREIGN KEY (`type`) REFERENCES `dev_vehicle_type` (`type`),
  CONSTRAINT `dev_vehicle_chk1` CHECK (`max_load_kg` > 0),
  CONSTRAINT `dev_vehicle_chk2` CHECK (`mileage` >= 0)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Table structure for table `dev_vehicle_assignment`
--

/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `dev_vehicle_assignment` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `vehicle_id` int(11) NOT NULL,
  `driver_id` int(11) NOT NULL,
  `assignment_date` date NOT NULL,
  `source` enum('automatic','manual','rescue') NOT NULL DEFAULT 'manual',
  `status` enum('proposed','confirmed','cancelled') NOT NULL DEFAULT 'proposed',
  `confirmed_by` int(11) DEFAULT NULL,
  `created_at` datetime NOT NULL DEFAULT current_timestamp(),
  `active_key` tinyint(4) GENERATED ALWAYS AS (if(`status` <> 'cancelled' and `source` <> 'rescue',1,NULL)) VIRTUAL,
  `row_version` int(11) NOT NULL DEFAULT 0,
  PRIMARY KEY (`id`),
  UNIQUE KEY `dev_uq_vehicle_assignment_vehicle_day` (`vehicle_id`,`assignment_date`,`active_key`),
  UNIQUE KEY `dev_uq_vehicle_assignment_driver_day` (`driver_id`,`assignment_date`,`active_key`),
  KEY `dev_idx_vehicle_assignment_date` (`assignment_date`,`vehicle_id`),
  KEY `dev_fk_vehicle_assignment_confirmed_by` (`confirmed_by`),
  CONSTRAINT `dev_fk_vehicle_assignment_confirmed_by` FOREIGN KEY (`confirmed_by`) REFERENCES `dev_app_user` (`id`) ON DELETE SET NULL,
  CONSTRAINT `dev_fk_vehicle_assignment_driver_id` FOREIGN KEY (`driver_id`) REFERENCES `dev_driver` (`id`),
  CONSTRAINT `dev_fk_vehicle_assignment_vehicle_id` FOREIGN KEY (`vehicle_id`) REFERENCES `dev_vehicle` (`id`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Table structure for table `dev_vehicle_incident`
--

/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `dev_vehicle_incident` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `vehicle_id` int(11) DEFAULT NULL,
  `driver_id` int(11) DEFAULT NULL,
  `route_id` int(11) DEFAULT NULL,
  `type` enum('breakdown','flat_tire','accident','out_of_fuel','other') NOT NULL,
  `source` enum('app_button','automatic_detection','manager') NOT NULL,
  `description` varchar(500) DEFAULT NULL,
  `latitude` decimal(9,6) DEFAULT NULL,
  `longitude` decimal(9,6) DEFAULT NULL,
  `status` enum('open','rescue_in_progress','resolved') NOT NULL DEFAULT 'open',
  `rescue_route_id` int(11) DEFAULT NULL,
  `reported_at` datetime NOT NULL DEFAULT current_timestamp(),
  `resolved_at` datetime DEFAULT NULL,
  `row_version` int(11) NOT NULL DEFAULT 0,
  PRIMARY KEY (`id`),
  KEY `dev_fk_vehicle_incident_vehicle_id` (`vehicle_id`),
  KEY `dev_fk_vehicle_incident_rescue_route_id` (`rescue_route_id`),
  KEY `dev_fk_vehicle_incident_route_id` (`route_id`),
  KEY `dev_fk_vehicle_incident_driver_id` (`driver_id`),
  CONSTRAINT `dev_fk_vehicle_incident_driver_id` FOREIGN KEY (`driver_id`) REFERENCES `dev_driver` (`id`),
  CONSTRAINT `dev_fk_vehicle_incident_rescue_route_id` FOREIGN KEY (`rescue_route_id`) REFERENCES `dev_route` (`id`) ON DELETE SET NULL,
  CONSTRAINT `dev_fk_vehicle_incident_route_id` FOREIGN KEY (`route_id`) REFERENCES `dev_route` (`id`),
  CONSTRAINT `dev_fk_vehicle_incident_vehicle_id` FOREIGN KEY (`vehicle_id`) REFERENCES `dev_vehicle` (`id`),
  CONSTRAINT `dev_vehicle_incident_chk1` CHECK (`vehicle_id` is null <> (`route_id` is null)),
  CONSTRAINT `dev_vehicle_incident_chk2` CHECK (`route_id` is null or `driver_id` is null),
  CONSTRAINT `dev_vehicle_incident_chk3` CHECK (`latitude` is null = (`longitude` is null) and (`latitude` is null or `latitude` between -90 and 90 and `longitude` between -180 and 180)),
  CONSTRAINT `dev_vehicle_incident_chk4` CHECK (`status` = 'resolved' = (`resolved_at` is not null))
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Table structure for table `dev_vehicle_maintenance`
--

/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `dev_vehicle_maintenance` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `vehicle_id` int(11) DEFAULT NULL,
  `type` enum('service','inspection','repair') NOT NULL,
  `incident_id` int(11) DEFAULT NULL,
  `description` varchar(500) DEFAULT NULL,
  `workshop` varchar(150) DEFAULT NULL,
  `start_date` date NOT NULL,
  `expected_end_date` date DEFAULT NULL,
  `end_date` date DEFAULT NULL,
  `mileage` int(11) DEFAULT NULL,
  `cost_cents` int(11) DEFAULT NULL,
  `document_id` int(11) DEFAULT NULL,
  `status` enum('scheduled','in_workshop','completed','cancelled') NOT NULL DEFAULT 'scheduled',
  `recorded_by` int(11) NOT NULL,
  `created_at` datetime NOT NULL DEFAULT current_timestamp(),
  `row_version` int(11) NOT NULL DEFAULT 0,
  PRIMARY KEY (`id`),
  KEY `dev_fk_vehicle_maintenance_vehicle_id` (`vehicle_id`),
  KEY `dev_fk_vehicle_maintenance_document_id` (`document_id`),
  KEY `dev_fk_vehicle_maintenance_recorded_by` (`recorded_by`),
  KEY `dev_fk_vehicle_maintenance_incident_id` (`incident_id`),
  CONSTRAINT `dev_fk_vehicle_maintenance_document_id` FOREIGN KEY (`document_id`) REFERENCES `dev_document` (`id`) ON DELETE SET NULL,
  CONSTRAINT `dev_fk_vehicle_maintenance_incident_id` FOREIGN KEY (`incident_id`) REFERENCES `dev_vehicle_incident` (`id`),
  CONSTRAINT `dev_fk_vehicle_maintenance_recorded_by` FOREIGN KEY (`recorded_by`) REFERENCES `dev_app_user` (`id`),
  CONSTRAINT `dev_fk_vehicle_maintenance_vehicle_id` FOREIGN KEY (`vehicle_id`) REFERENCES `dev_vehicle` (`id`),
  CONSTRAINT `dev_vehicle_maintenance_chk1` CHECK (`cost_cents` is null or `cost_cents` >= 0),
  CONSTRAINT `dev_vehicle_maintenance_chk2` CHECK (`vehicle_id` is null <> (`incident_id` is null)),
  CONSTRAINT `dev_vehicle_maintenance_chk3` CHECK (`status` = 'completed' = (`end_date` is not null)),
  CONSTRAINT `dev_vehicle_maintenance_chk4` CHECK ((`end_date` is null or `end_date` >= `start_date`) and (`expected_end_date` is null or `expected_end_date` >= `start_date`)),
  CONSTRAINT `dev_vehicle_maintenance_chk5` CHECK (`mileage` is null or `mileage` >= 0)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Table structure for table `dev_vehicle_model`
--

/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `dev_vehicle_model` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `make` varchar(80) NOT NULL,
  `model` varchar(80) NOT NULL,
  PRIMARY KEY (`id`),
  UNIQUE KEY `dev_uq_vehicle_model` (`make`,`model`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Table structure for table `dev_vehicle_position`
--

/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `dev_vehicle_position` (
  `id` bigint(20) NOT NULL AUTO_INCREMENT,
  `vehicle_id` int(11) DEFAULT NULL,
  `route_id` int(11) DEFAULT NULL,
  `latitude` decimal(9,6) NOT NULL,
  `longitude` decimal(9,6) NOT NULL,
  `speed_kmh` decimal(5,1) DEFAULT NULL,
  `simulated` tinyint(1) NOT NULL DEFAULT 0,
  `recorded_at` datetime(3) NOT NULL DEFAULT current_timestamp(3),
  PRIMARY KEY (`id`),
  KEY `dev_idx_vehicle_position_time` (`vehicle_id`,`recorded_at`),
  KEY `dev_idx_vehicle_position_route_time` (`route_id`,`recorded_at`),
  CONSTRAINT `dev_fk_vehicle_position_route_id` FOREIGN KEY (`route_id`) REFERENCES `dev_route` (`id`),
  CONSTRAINT `dev_fk_vehicle_position_vehicle_id` FOREIGN KEY (`vehicle_id`) REFERENCES `dev_vehicle` (`id`),
  CONSTRAINT `dev_vehicle_position_chk1` CHECK (`vehicle_id` is null <> (`route_id` is null)),
  CONSTRAINT `dev_vehicle_position_chk2` CHECK (`latitude` between -90 and 90 and `longitude` between -180 and 180)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Table structure for table `dev_vehicle_type`
--

/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `dev_vehicle_type` (
  `type` enum('motorbike','van','truck') NOT NULL,
  `required_license` enum('A','B','C') NOT NULL,
  PRIMARY KEY (`type`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Table structure for table `dev_warehouse`
--

/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `dev_warehouse` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `name` varchar(150) NOT NULL,
  `address` varchar(200) NOT NULL,
  `postal_code` char(5) NOT NULL,
  `city` varchar(80) NOT NULL,
  `latitude` decimal(9,6) DEFAULT NULL,
  `longitude` decimal(9,6) DEFAULT NULL,
  `active` tinyint(1) NOT NULL DEFAULT 1,
  PRIMARY KEY (`id`),
  UNIQUE KEY `dev_uq_warehouse_name` (`name`),
  CONSTRAINT `dev_warehouse_chk1` CHECK (`latitude` is null = (`longitude` is null) and (`latitude` is null or `latitude` between -90 and 90 and `longitude` between -180 and 180)),
  CONSTRAINT `dev_warehouse_chk2` CHECK (`postal_code` regexp '^[0-9]{5}$')
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Table structure for table `dev_warehouse_sector`
--

/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `dev_warehouse_sector` (
  `id` int(11) NOT NULL AUTO_INCREMENT,
  `warehouse_id` int(11) NOT NULL,
  `code` varchar(20) NOT NULL,
  `description` varchar(255) DEFAULT NULL,
  `capacity` int(11) NOT NULL,
  `active` tinyint(1) NOT NULL DEFAULT 1,
  PRIMARY KEY (`id`),
  UNIQUE KEY `dev_uq_warehouse_sector_code` (`warehouse_id`,`code`),
  CONSTRAINT `dev_fk_warehouse_sector_warehouse_id` FOREIGN KEY (`warehouse_id`) REFERENCES `dev_warehouse` (`id`),
  CONSTRAINT `dev_warehouse_sector_chk1` CHECK (`capacity` >= 0)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
/*!40101 SET character_set_client = @saved_cs_client */;


--
-- Final view structure for view `dev_v_collaborator`
--

/*!50001 DROP VIEW IF EXISTS `dev_v_collaborator`*/;
/*!50001 SET @saved_cs_client          = @@character_set_client */;
/*!50001 SET @saved_cs_results         = @@character_set_results */;
/*!50001 SET @saved_col_connection     = @@collation_connection */;
/*!50001 SET character_set_client      = utf8mb4 */;
/*!50001 SET character_set_results     = utf8mb4 */;
/*!50001 SET collation_connection      = utf8mb4_uca1400_ai_ci */;
/*!50001 CREATE ALGORITHM=UNDEFINED */
/*!50013 SQL SECURITY INVOKER */
/*!50001 VIEW `dev_v_collaborator` AS select `c`.`id` AS `id`,`c`.`type` AS `type`,`c`.`tax_id` AS `tax_id`,`c`.`legal_name` AS `legal_name`,`c`.`trade_name` AS `trade_name`,`c`.`email` AS `email`,`c`.`phone` AS `phone`,`c`.`address` AS `address`,`c`.`postal_code` AS `postal_code`,`c`.`city` AS `city`,`c`.`iban` AS `iban`,`c`.`user_id` AS `user_id`,`c`.`active` AS `active`,`c`.`created_at` AS `created_at`,`c`.`updated_at` AS `updated_at`,`c`.`row_version` AS `row_version`,`c`.`active` = 1 and exists(select 1 from `dev_logistics_application` `a` where `a`.`collaborator_id` = `c`.`id` and `a`.`service` = 'driver' and `a`.`status` = 'approved' limit 1) AS `is_driver`,`c`.`active` = 1 and exists(select 1 from `dev_logistics_application` `a` where `a`.`collaborator_id` = `c`.`id` and `a`.`service` = 'pickup_point' and `a`.`status` = 'approved' limit 1) AS `is_pickup_point`,`c`.`active` = 1 and exists(select 1 from `dev_v_sales_agreement` `s` where `s`.`collaborator_id` = `c`.`id` and `s`.`in_force` = 1 limit 1) AS `is_seller` from `dev_collaborator` `c` */;
/*!50001 SET character_set_client      = @saved_cs_client */;
/*!50001 SET character_set_results     = @saved_cs_results */;
/*!50001 SET collation_connection      = @saved_col_connection */;

--
-- Final view structure for view `dev_v_customer`
--

/*!50001 DROP VIEW IF EXISTS `dev_v_customer`*/;
/*!50001 SET @saved_cs_client          = @@character_set_client */;
/*!50001 SET @saved_cs_results         = @@character_set_results */;
/*!50001 SET @saved_col_connection     = @@collation_connection */;
/*!50001 SET character_set_client      = utf8mb4 */;
/*!50001 SET character_set_results     = utf8mb4 */;
/*!50001 SET collation_connection      = utf8mb4_uca1400_ai_ci */;
/*!50001 CREATE ALGORITHM=UNDEFINED */
/*!50013 SQL SECURITY INVOKER */
/*!50001 VIEW `dev_v_customer` AS select `c`.`id` AS `id`,`c`.`type` AS `type`,`c`.`tax_id` AS `tax_id`,`c`.`name` AS `name`,`c`.`email` AS `email`,`c`.`phone` AS `phone`,`c`.`address` AS `address`,`c`.`postal_code` AS `postal_code`,`c`.`city` AS `city`,`c`.`latitude` AS `latitude`,`c`.`longitude` AS `longitude`,`c`.`billing_mode` AS `billing_mode`,`c`.`billing_day` AS `billing_day`,`c`.`max_installments` AS `max_installments`,`c`.`user_id` AS `user_id`,`c`.`active` AS `active`,`c`.`created_at` AS `created_at`,`c`.`updated_at` AS `updated_at`,`c`.`row_version` AS `row_version`,`p`.`name` AS `province` from (`dev_customer` `c` left join `dev_province` `p` on(`p`.`code` = left(`c`.`postal_code`,2))) */;
/*!50001 SET character_set_client      = @saved_cs_client */;
/*!50001 SET character_set_results     = @saved_cs_results */;
/*!50001 SET collation_connection      = @saved_col_connection */;

--
-- Final view structure for view `dev_v_customer_order`
--

/*!50001 DROP VIEW IF EXISTS `dev_v_customer_order`*/;
/*!50001 SET @saved_cs_client          = @@character_set_client */;
/*!50001 SET @saved_cs_results         = @@character_set_results */;
/*!50001 SET @saved_col_connection     = @@collation_connection */;
/*!50001 SET character_set_client      = utf8mb4 */;
/*!50001 SET character_set_results     = utf8mb4 */;
/*!50001 SET collation_connection      = utf8mb4_uca1400_ai_ci */;
/*!50001 CREATE ALGORITHM=UNDEFINED */
/*!50013 SQL SECURITY INVOKER */
/*!50001 VIEW `dev_v_customer_order` AS select `o`.`id` AS `id`,`o`.`number` AS `number`,`o`.`customer_id` AS `customer_id`,`o`.`order_date` AS `order_date`,`o`.`channel` AS `channel`,`o`.`status` AS `status`,`o`.`handled_by` AS `handled_by`,`o`.`notes` AS `notes`,`o`.`created_at` AS `created_at`,`o`.`updated_at` AS `updated_at`,`o`.`row_version` AS `row_version`,cast(coalesce(`t`.`base`,0) as signed) AS `base_cents`,cast(coalesce(`t`.`tax`,0) as signed) AS `tax_cents`,cast(coalesce(`t`.`base` + `t`.`tax`,0) as signed) AS `total_cents` from (`dev_customer_order` `o` left join (select `l`.`order_id` AS `order_id`,sum(`l`.`base`) AS `base`,sum(`l`.`tax`) AS `tax` from (select `dev_order_line`.`order_id` AS `order_id`,sum(`dev_order_line`.`quantity` * `dev_order_line`.`unit_price_cents`) AS `base`,round(sum(`dev_order_line`.`quantity` * `dev_order_line`.`unit_price_cents`) * `dev_order_line`.`vat_rate` / 100,0) AS `tax` from `dev_order_line` group by `dev_order_line`.`order_id`,`dev_order_line`.`vat_rate`) `l` group by `l`.`order_id`) `t` on(`t`.`order_id` = `o`.`id`)) */;
/*!50001 SET character_set_client      = @saved_cs_client */;
/*!50001 SET character_set_results     = @saved_cs_results */;
/*!50001 SET collation_connection      = @saved_col_connection */;

--
-- Final view structure for view `dev_v_delivery`
--

/*!50001 DROP VIEW IF EXISTS `dev_v_delivery`*/;
/*!50001 SET @saved_cs_client          = @@character_set_client */;
/*!50001 SET @saved_cs_results         = @@character_set_results */;
/*!50001 SET @saved_col_connection     = @@collation_connection */;
/*!50001 SET character_set_client      = utf8mb4 */;
/*!50001 SET character_set_results     = utf8mb4 */;
/*!50001 SET collation_connection      = utf8mb4_uca1400_ai_ci */;
/*!50001 CREATE ALGORITHM=UNDEFINED */
/*!50013 SQL SECURITY INVOKER */
/*!50001 VIEW `dev_v_delivery` AS select `d`.`id` AS `id`,`d`.`shipment_id` AS `shipment_id`,`d`.`driver_id` AS `driver_id`,`d`.`pickup_point_id` AS `pickup_point_id`,`d`.`receiver_name` AS `receiver_name`,`d`.`receiver_id_number` AS `receiver_id_number`,`d`.`id_number_valid` AS `id_number_valid`,`d`.`signature_path` AS `signature_path`,`d`.`pin_verified` AS `pin_verified`,`h`.`changed_at` AS `delivered_at`,`h`.`latitude` AS `latitude`,`h`.`longitude` AS `longitude`,`h`.`user_id` AS `recorded_by` from (`dev_delivery` `d` left join `dev_shipment_status_history` `h` on(`h`.`shipment_id` = `d`.`shipment_id` and `h`.`sequence` = (select max(`x`.`sequence`) from `dev_shipment_status_history` `x` where `x`.`shipment_id` = `d`.`shipment_id` and `x`.`status` = 'delivered'))) */;
/*!50001 SET character_set_client      = @saved_cs_client */;
/*!50001 SET character_set_results     = @saved_cs_results */;
/*!50001 SET collation_connection      = @saved_col_connection */;

--
-- Final view structure for view `dev_v_image`
--

/*!50001 DROP VIEW IF EXISTS `dev_v_image`*/;
/*!50001 SET @saved_cs_client          = @@character_set_client */;
/*!50001 SET @saved_cs_results         = @@character_set_results */;
/*!50001 SET @saved_col_connection     = @@collation_connection */;
/*!50001 SET character_set_client      = utf8mb4 */;
/*!50001 SET character_set_results     = utf8mb4 */;
/*!50001 SET collation_connection      = utf8mb4_uca1400_ai_ci */;
/*!50001 CREATE ALGORITHM=UNDEFINED */
/*!50013 SQL SECURITY INVOKER */
/*!50001 VIEW `dev_v_image` AS select `i`.`id` AS `id`,`s`.`app` AS `app`,`s`.`code` AS `screen`,`i`.`image_key` AS `image_key`,`l`.`code` AS `language_code`,coalesce(`tr`.`file_id`,`df`.`file_id`) AS `file_id`,coalesce(`tr`.`alt_text`,`df`.`alt_text`) AS `alt_text`,`tr`.`image_id` is null AS `is_fallback` from (((((`dev_image` `i` join `dev_screen` `s` on(`s`.`id` = `i`.`screen_id`)) join `dev_language` `l` on(`l`.`active` = 1)) left join `dev_image_translation` `tr` on(`tr`.`image_id` = `i`.`id` and `tr`.`language_code` = `l`.`code`)) left join `dev_language` `dl` on(`dl`.`default_key` = 1)) left join `dev_image_translation` `df` on(`df`.`image_id` = `i`.`id` and `df`.`language_code` = `dl`.`code`)) */;
/*!50001 SET character_set_client      = @saved_cs_client */;
/*!50001 SET character_set_results     = @saved_cs_results */;
/*!50001 SET collation_connection      = @saved_col_connection */;

--
-- Final view structure for view `dev_v_invoice`
--

/*!50001 DROP VIEW IF EXISTS `dev_v_invoice`*/;
/*!50001 SET @saved_cs_client          = @@character_set_client */;
/*!50001 SET @saved_cs_results         = @@character_set_results */;
/*!50001 SET @saved_col_connection     = @@collation_connection */;
/*!50001 SET character_set_client      = utf8mb4 */;
/*!50001 SET character_set_results     = utf8mb4 */;
/*!50001 SET collation_connection      = utf8mb4_uca1400_ai_ci */;
/*!50001 CREATE ALGORITHM=UNDEFINED */
/*!50013 SQL SECURITY INVOKER */
/*!50001 VIEW `dev_v_invoice` AS select `i`.`id` AS `id`,`i`.`number` AS `number`,`i`.`customer_id` AS `customer_id`,`i`.`issue_date` AS `issue_date`,`i`.`due_date` AS `due_date`,`i`.`base_cents` AS `base_cents`,`i`.`tax_cents` AS `tax_cents`,`i`.`total_cents` AS `total_cents`,`i`.`installments` AS `installments`,`i`.`voided` AS `voided`,`i`.`issued_by` AS `issued_by`,`i`.`created_at` AS `created_at`,case when `i`.`voided` = 1 then 'voided' when (select coalesce(sum(`p`.`amount_cents`),0) from `dev_payment` `p` where `p`.`invoice_id` = `i`.`id` and `p`.`status` = 'collected') >= `i`.`total_cents` then 'paid' when `i`.`due_date` < curdate() then 'overdue' else 'pending' end AS `status` from `dev_invoice` `i` */;
/*!50001 SET character_set_client      = @saved_cs_client */;
/*!50001 SET character_set_results     = @saved_cs_results */;
/*!50001 SET collation_connection      = @saved_col_connection */;

--
-- Final view structure for view `dev_v_message`
--

/*!50001 DROP VIEW IF EXISTS `dev_v_message`*/;
/*!50001 SET @saved_cs_client          = @@character_set_client */;
/*!50001 SET @saved_cs_results         = @@character_set_results */;
/*!50001 SET @saved_col_connection     = @@collation_connection */;
/*!50001 SET character_set_client      = utf8mb4 */;
/*!50001 SET character_set_results     = utf8mb4 */;
/*!50001 SET collation_connection      = utf8mb4_uca1400_ai_ci */;
/*!50001 CREATE ALGORITHM=UNDEFINED */
/*!50013 SQL SECURITY INVOKER */
/*!50001 VIEW `dev_v_message` AS select `m`.`id` AS `id`,`m`.`sender_id` AS `sender_id`,`m`.`reply_to_id` AS `reply_to_id`,`m`.`subject` AS `subject`,`m`.`body` AS `body`,`m`.`status` AS `status`,`m`.`sent_at` AS `sent_at`,`m`.`created_at` AS `created_at`,if(exists(select 1 from `dev_app_user` `u` where `u`.`id` = `m`.`sender_id` and `u`.`type` = 'collaborator' limit 1) or exists(select 1 from (`dev_message_recipient` `r` join `dev_app_user` `u` on(`u`.`id` = `r`.`user_id`)) where `r`.`message_id` = `m`.`id` and `u`.`type` = 'collaborator' limit 1),'external','internal') AS `type` from `dev_message` `m` */;
/*!50001 SET character_set_client      = @saved_cs_client */;
/*!50001 SET character_set_results     = @saved_cs_results */;
/*!50001 SET collation_connection      = @saved_col_connection */;

--
-- Final view structure for view `dev_v_order_line`
--

/*!50001 DROP VIEW IF EXISTS `dev_v_order_line`*/;
/*!50001 SET @saved_cs_client          = @@character_set_client */;
/*!50001 SET @saved_cs_results         = @@character_set_results */;
/*!50001 SET @saved_col_connection     = @@collation_connection */;
/*!50001 SET character_set_client      = utf8mb4 */;
/*!50001 SET character_set_results     = utf8mb4 */;
/*!50001 SET collation_connection      = utf8mb4_uca1400_ai_ci */;
/*!50001 CREATE ALGORITHM=UNDEFINED */
/*!50013 SQL SECURITY INVOKER */
/*!50001 VIEW `dev_v_order_line` AS select `l`.`id` AS `id`,`l`.`order_id` AS `order_id`,`l`.`product_id` AS `product_id`,`l`.`quantity` AS `quantity`,`l`.`unit_price_cents` AS `unit_price_cents`,`l`.`vat_rate` AS `vat_rate`,`l`.`agreement_id` AS `agreement_id`,`l`.`payout_id` AS `payout_id`,`a`.`collaborator_id` AS `collaborator_id`,`s`.`commission_pct` AS `commission_pct` from ((`dev_order_line` `l` left join `dev_sales_agreement` `a` on(`a`.`id` = `l`.`agreement_id`)) left join `dev_sales_negotiation_step` `s` on(`s`.`agreement_id` = `a`.`id` and `s`.`sequence` = `a`.`accepted_sequence`)) */;
/*!50001 SET character_set_client      = @saved_cs_client */;
/*!50001 SET character_set_results     = @saved_cs_results */;
/*!50001 SET collation_connection      = @saved_col_connection */;

--
-- Final view structure for view `dev_v_route`
--

/*!50001 DROP VIEW IF EXISTS `dev_v_route`*/;
/*!50001 SET @saved_cs_client          = @@character_set_client */;
/*!50001 SET @saved_cs_results         = @@character_set_results */;
/*!50001 SET @saved_col_connection     = @@collation_connection */;
/*!50001 SET character_set_client      = utf8mb4 */;
/*!50001 SET character_set_results     = utf8mb4 */;
/*!50001 SET collation_connection      = utf8mb4_uca1400_ai_ci */;
/*!50001 CREATE ALGORITHM=UNDEFINED */
/*!50013 SQL SECURITY INVOKER */
/*!50001 VIEW `dev_v_route` AS select `r`.`id` AS `id`,`r`.`assignment_id` AS `assignment_id`,`r`.`status` AS `status`,`r`.`deviation_threshold_m` AS `deviation_threshold_m`,`r`.`route_geometry` AS `route_geometry`,`r`.`confirmed_by` AS `confirmed_by`,`r`.`confirmed_at` AS `confirmed_at`,`r`.`started_at` AS `started_at`,`r`.`finished_at` AS `finished_at`,`r`.`open_key` AS `open_key`,`r`.`row_version` AS `row_version`,`a`.`assignment_date` AS `route_date`,`a`.`vehicle_id` AS `vehicle_id`,`a`.`driver_id` AS `driver_id` from (`dev_route` `r` join `dev_vehicle_assignment` `a` on(`a`.`id` = `r`.`assignment_id`)) */;
/*!50001 SET character_set_client      = @saved_cs_client */;
/*!50001 SET character_set_results     = @saved_cs_results */;
/*!50001 SET collation_connection      = @saved_col_connection */;

--
-- Final view structure for view `dev_v_sales_agreement`
--

/*!50001 DROP VIEW IF EXISTS `dev_v_sales_agreement`*/;
/*!50001 SET @saved_cs_client          = @@character_set_client */;
/*!50001 SET @saved_cs_results         = @@character_set_results */;
/*!50001 SET @saved_col_connection     = @@collation_connection */;
/*!50001 SET character_set_client      = utf8mb4 */;
/*!50001 SET character_set_results     = utf8mb4 */;
/*!50001 SET collation_connection      = utf8mb4_uca1400_ai_ci */;
/*!50001 CREATE ALGORITHM=UNDEFINED */
/*!50013 SQL SECURITY INVOKER */
/*!50001 VIEW `dev_v_sales_agreement` AS select `a`.`id` AS `id`,`a`.`collaborator_id` AS `collaborator_id`,`a`.`status` AS `status`,`a`.`accepted_sequence` AS `accepted_sequence`,`a`.`end_date` AS `end_date`,`a`.`contract_document_id` AS `contract_document_id`,`a`.`negotiated_by` AS `negotiated_by`,`a`.`status_reason` AS `status_reason`,`a`.`created_at` AS `created_at`,`a`.`updated_at` AS `updated_at`,`a`.`current_key` AS `current_key`,`a`.`row_version` AS `row_version`,`s`.`sequence` AS `terms_sequence`,`s`.`commission_pct` AS `commission_pct`,`s`.`payout_day` AS `payout_day`,`s`.`start_date` AS `start_date`,`a`.`status` = 'agreed' and `s`.`start_date` <= utc_date() and (`a`.`end_date` is null or `a`.`end_date` >= utc_date()) AS `in_force` from (`dev_sales_agreement` `a` left join `dev_sales_negotiation_step` `s` on(`s`.`agreement_id` = `a`.`id` and `s`.`sequence` = coalesce(`a`.`accepted_sequence`,(select max(`x`.`sequence`) from `dev_sales_negotiation_step` `x` where `x`.`agreement_id` = `a`.`id`)))) */;
/*!50001 SET character_set_client      = @saved_cs_client */;
/*!50001 SET character_set_results     = @saved_cs_results */;
/*!50001 SET collation_connection      = @saved_col_connection */;

--
-- Final view structure for view `dev_v_seller_payout`
--

/*!50001 DROP VIEW IF EXISTS `dev_v_seller_payout`*/;
/*!50001 SET @saved_cs_client          = @@character_set_client */;
/*!50001 SET @saved_cs_results         = @@character_set_results */;
/*!50001 SET @saved_col_connection     = @@collation_connection */;
/*!50001 SET character_set_client      = utf8mb4 */;
/*!50001 SET character_set_results     = utf8mb4 */;
/*!50001 SET collation_connection      = utf8mb4_uca1400_ai_ci */;
/*!50001 CREATE ALGORITHM=UNDEFINED */
/*!50013 SQL SECURITY INVOKER */
/*!50001 VIEW `dev_v_seller_payout` AS select `p`.`id` AS `id`,`p`.`collaborator_id` AS `collaborator_id`,`p`.`created_at` AS `created_at`,`p`.`paid_at` AS `paid_at`,`p`.`transfer_reference` AS `transfer_reference`,`p`.`recorded_by` AS `recorded_by`,cast(coalesce(sum(`l`.`quantity` * `l`.`unit_price_cents`),0) as signed) AS `sales_cents`,cast(coalesce(sum(round(`l`.`quantity` * `l`.`unit_price_cents` * `l`.`commission_pct` / 100,0)),0) as signed) AS `commission_cents`,cast(coalesce(sum(`l`.`quantity` * `l`.`unit_price_cents` - round(`l`.`quantity` * `l`.`unit_price_cents` * `l`.`commission_pct` / 100,0)),0) as signed) AS `amount_cents` from (`dev_seller_payout` `p` left join `dev_v_order_line` `l` on(`l`.`payout_id` = `p`.`id`)) group by `p`.`id` */;
/*!50001 SET character_set_client      = @saved_cs_client */;
/*!50001 SET character_set_results     = @saved_cs_results */;
/*!50001 SET collation_connection      = @saved_col_connection */;

--
-- Final view structure for view `dev_v_shipment`
--

/*!50001 DROP VIEW IF EXISTS `dev_v_shipment`*/;
/*!50001 SET @saved_cs_client          = @@character_set_client */;
/*!50001 SET @saved_cs_results         = @@character_set_results */;
/*!50001 SET @saved_col_connection     = @@collation_connection */;
/*!50001 SET character_set_client      = utf8mb4 */;
/*!50001 SET character_set_results     = utf8mb4 */;
/*!50001 SET collation_connection      = utf8mb4_uca1400_ai_ci */;
/*!50001 CREATE ALGORITHM=UNDEFINED */
/*!50013 SQL SECURITY INVOKER */
/*!50001 VIEW `dev_v_shipment` AS select `s`.`id` AS `id`,`s`.`tracking_code` AS `tracking_code`,`s`.`qr_code` AS `qr_code`,`s`.`customer_id` AS `customer_id`,`s`.`order_id` AS `order_id`,`s`.`original_shipment_id` AS `original_shipment_id`,`s`.`is_return` AS `is_return`,`s`.`rate_id` AS `rate_id`,`s`.`sender_name` AS `sender_name`,`s`.`sender_address` AS `sender_address`,`s`.`recipient_name` AS `recipient_name`,`s`.`recipient_email` AS `recipient_email`,`s`.`recipient_phone` AS `recipient_phone`,`s`.`recipient_address` AS `recipient_address`,`s`.`recipient_postal_code` AS `recipient_postal_code`,`s`.`recipient_city` AS `recipient_city`,`s`.`destination_latitude` AS `destination_latitude`,`s`.`destination_longitude` AS `destination_longitude`,`s`.`pickup_point_id` AS `pickup_point_id`,`s`.`sector_id` AS `sector_id`,`s`.`suggested_vehicle_id` AS `suggested_vehicle_id`,`s`.`weight_g` AS `weight_g`,`s`.`length_cm` AS `length_cm`,`s`.`width_cm` AS `width_cm`,`s`.`height_cm` AS `height_cm`,`s`.`amount_cents` AS `amount_cents`,`s`.`declared_value_cents` AS `declared_value_cents`,`s`.`pin_hash` AS `pin_hash`,`s`.`created_by` AS `created_by`,`s`.`created_at` AS `created_at`,`s`.`updated_at` AS `updated_at`,`s`.`row_version` AS `row_version`,`h`.`status` AS `status`,`h`.`sequence` AS `status_sequence`,`h`.`changed_at` AS `status_changed_at`,(select `t`.`estimated_time` from `dev_route_stop` `t` where `t`.`shipment_id` = `s`.`id` and `t`.`status` <> 'reassigned' order by `t`.`id` desc limit 1) AS `estimated_time` from (`dev_shipment` `s` left join `dev_shipment_status_history` `h` on(`h`.`shipment_id` = `s`.`id` and `h`.`sequence` = (select max(`x`.`sequence`) from `dev_shipment_status_history` `x` where `x`.`shipment_id` = `s`.`id`))) */;
/*!50001 SET character_set_client      = @saved_cs_client */;
/*!50001 SET character_set_results     = @saved_cs_results */;
/*!50001 SET collation_connection      = @saved_col_connection */;

--
-- Final view structure for view `dev_v_text`
--

/*!50001 DROP VIEW IF EXISTS `dev_v_text`*/;
/*!50001 SET @saved_cs_client          = @@character_set_client */;
/*!50001 SET @saved_cs_results         = @@character_set_results */;
/*!50001 SET @saved_col_connection     = @@collation_connection */;
/*!50001 SET character_set_client      = utf8mb4 */;
/*!50001 SET character_set_results     = utf8mb4 */;
/*!50001 SET collation_connection      = utf8mb4_uca1400_ai_ci */;
/*!50001 CREATE ALGORITHM=UNDEFINED */
/*!50013 SQL SECURITY INVOKER */
/*!50001 VIEW `dev_v_text` AS select `t`.`id` AS `id`,`s`.`app` AS `app`,`s`.`code` AS `screen`,`t`.`text_key` AS `text_key`,`l`.`code` AS `language_code`,coalesce(`tr`.`content`,`df`.`content`) AS `content`,`tr`.`text_id` is null AS `is_fallback` from (((((`dev_text` `t` join `dev_screen` `s` on(`s`.`id` = `t`.`screen_id`)) join `dev_language` `l` on(`l`.`active` = 1)) left join `dev_text_translation` `tr` on(`tr`.`text_id` = `t`.`id` and `tr`.`language_code` = `l`.`code`)) left join `dev_language` `dl` on(`dl`.`default_key` = 1)) left join `dev_text_translation` `df` on(`df`.`text_id` = `t`.`id` and `df`.`language_code` = `dl`.`code`)) */;
/*!50001 SET character_set_client      = @saved_cs_client */;
/*!50001 SET character_set_results     = @saved_cs_results */;
/*!50001 SET collation_connection      = @saved_col_connection */;

--
-- Final view structure for view `dev_v_vehicle`
--

/*!50001 DROP VIEW IF EXISTS `dev_v_vehicle`*/;
/*!50001 SET @saved_cs_client          = @@character_set_client */;
/*!50001 SET @saved_cs_results         = @@character_set_results */;
/*!50001 SET @saved_col_connection     = @@collation_connection */;
/*!50001 SET character_set_client      = utf8mb4 */;
/*!50001 SET character_set_results     = utf8mb4 */;
/*!50001 SET collation_connection      = utf8mb4_uca1400_ai_ci */;
/*!50001 CREATE ALGORITHM=UNDEFINED */
/*!50013 SQL SECURITY INVOKER */
/*!50001 VIEW `dev_v_vehicle` AS select `v`.`id` AS `id`,`v`.`plate_number` AS `plate_number`,`v`.`type` AS `type`,`v`.`model_id` AS `model_id`,`v`.`max_load_kg` AS `max_load_kg`,`v`.`max_volume_m3` AS `max_volume_m3`,`v`.`mileage` AS `mileage`,`v`.`inspection_date` AS `inspection_date`,`v`.`next_service_date` AS `next_service_date`,`v`.`status` AS `status`,`v`.`notes` AS `notes`,`v`.`row_version` AS `row_version`,`m`.`make` AS `make`,`m`.`model` AS `model`,`t`.`required_license` AS `required_license` from ((`dev_vehicle` `v` join `dev_vehicle_type` `t` on(`t`.`type` = `v`.`type`)) left join `dev_vehicle_model` `m` on(`m`.`id` = `v`.`model_id`)) */;
/*!50001 SET character_set_client      = @saved_cs_client */;
/*!50001 SET character_set_results     = @saved_cs_results */;
/*!50001 SET collation_connection      = @saved_col_connection */;

--
-- Final view structure for view `dev_v_vehicle_incident`
--

/*!50001 DROP VIEW IF EXISTS `dev_v_vehicle_incident`*/;
/*!50001 SET @saved_cs_client          = @@character_set_client */;
/*!50001 SET @saved_cs_results         = @@character_set_results */;
/*!50001 SET @saved_col_connection     = @@collation_connection */;
/*!50001 SET character_set_client      = utf8mb4 */;
/*!50001 SET character_set_results     = utf8mb4 */;
/*!50001 SET collation_connection      = utf8mb4_uca1400_ai_ci */;
/*!50001 CREATE ALGORITHM=UNDEFINED */
/*!50013 SQL SECURITY INVOKER */
/*!50001 VIEW `dev_v_vehicle_incident` AS select `i`.`id` AS `id`,coalesce(`i`.`vehicle_id`,`a`.`vehicle_id`) AS `vehicle_id`,coalesce(`i`.`driver_id`,`a`.`driver_id`) AS `driver_id`,`i`.`route_id` AS `route_id`,`i`.`type` AS `type`,`i`.`source` AS `source`,`i`.`description` AS `description`,`i`.`latitude` AS `latitude`,`i`.`longitude` AS `longitude`,`i`.`status` AS `status`,`i`.`rescue_route_id` AS `rescue_route_id`,`ra`.`vehicle_id` AS `rescue_vehicle_id`,`i`.`reported_at` AS `reported_at`,`i`.`resolved_at` AS `resolved_at`,`i`.`row_version` AS `row_version` from ((((`dev_vehicle_incident` `i` left join `dev_route` `r` on(`r`.`id` = `i`.`route_id`)) left join `dev_vehicle_assignment` `a` on(`a`.`id` = `r`.`assignment_id`)) left join `dev_route` `rr` on(`rr`.`id` = `i`.`rescue_route_id`)) left join `dev_vehicle_assignment` `ra` on(`ra`.`id` = `rr`.`assignment_id`)) */;
/*!50001 SET character_set_client      = @saved_cs_client */;
/*!50001 SET character_set_results     = @saved_cs_results */;
/*!50001 SET collation_connection      = @saved_col_connection */;

--
-- Final view structure for view `dev_v_vehicle_maintenance`
--

/*!50001 DROP VIEW IF EXISTS `dev_v_vehicle_maintenance`*/;
/*!50001 SET @saved_cs_client          = @@character_set_client */;
/*!50001 SET @saved_cs_results         = @@character_set_results */;
/*!50001 SET @saved_col_connection     = @@collation_connection */;
/*!50001 SET character_set_client      = utf8mb4 */;
/*!50001 SET character_set_results     = utf8mb4 */;
/*!50001 SET collation_connection      = utf8mb4_uca1400_ai_ci */;
/*!50001 CREATE ALGORITHM=UNDEFINED */
/*!50013 SQL SECURITY INVOKER */
/*!50001 VIEW `dev_v_vehicle_maintenance` AS select `m`.`id` AS `id`,coalesce(`m`.`vehicle_id`,`i`.`vehicle_id`,`a`.`vehicle_id`) AS `vehicle_id`,`m`.`type` AS `type`,`m`.`incident_id` AS `incident_id`,`m`.`description` AS `description`,`m`.`workshop` AS `workshop`,`m`.`start_date` AS `start_date`,`m`.`expected_end_date` AS `expected_end_date`,`m`.`end_date` AS `end_date`,`m`.`mileage` AS `mileage`,`m`.`cost_cents` AS `cost_cents`,`m`.`document_id` AS `document_id`,`m`.`status` AS `status`,`m`.`recorded_by` AS `recorded_by`,`m`.`created_at` AS `created_at`,`m`.`row_version` AS `row_version` from (((`dev_vehicle_maintenance` `m` left join `dev_vehicle_incident` `i` on(`i`.`id` = `m`.`incident_id`)) left join `dev_route` `r` on(`r`.`id` = `i`.`route_id`)) left join `dev_vehicle_assignment` `a` on(`a`.`id` = `r`.`assignment_id`)) */;
/*!50001 SET character_set_client      = @saved_cs_client */;
/*!50001 SET character_set_results     = @saved_cs_results */;
/*!50001 SET collation_connection      = @saved_col_connection */;

--
-- Final view structure for view `dev_v_vehicle_position`
--

/*!50001 DROP VIEW IF EXISTS `dev_v_vehicle_position`*/;
/*!50001 SET @saved_cs_client          = @@character_set_client */;
/*!50001 SET @saved_cs_results         = @@character_set_results */;
/*!50001 SET @saved_col_connection     = @@collation_connection */;
/*!50001 SET character_set_client      = utf8mb4 */;
/*!50001 SET character_set_results     = utf8mb4 */;
/*!50001 SET collation_connection      = utf8mb4_uca1400_ai_ci */;
/*!50001 CREATE ALGORITHM=UNDEFINED */
/*!50013 SQL SECURITY INVOKER */
/*!50001 VIEW `dev_v_vehicle_position` AS select `p`.`id` AS `id`,coalesce(`p`.`vehicle_id`,`a`.`vehicle_id`) AS `vehicle_id`,`p`.`route_id` AS `route_id`,`p`.`latitude` AS `latitude`,`p`.`longitude` AS `longitude`,`p`.`speed_kmh` AS `speed_kmh`,`p`.`simulated` AS `simulated`,`p`.`recorded_at` AS `recorded_at` from ((`dev_vehicle_position` `p` left join `dev_route` `r` on(`r`.`id` = `p`.`route_id`)) left join `dev_vehicle_assignment` `a` on(`a`.`id` = `r`.`assignment_id`)) */;
/*!50001 SET character_set_client      = @saved_cs_client */;
/*!50001 SET character_set_results     = @saved_cs_results */;
/*!50001 SET collation_connection      = @saved_col_connection */;
/*!40103 SET TIME_ZONE=@OLD_TIME_ZONE */;

/*!40101 SET SQL_MODE=@OLD_SQL_MODE */;
/*!40014 SET FOREIGN_KEY_CHECKS=@OLD_FOREIGN_KEY_CHECKS */;
/*!40014 SET UNIQUE_CHECKS=@OLD_UNIQUE_CHECKS */;
/*!40101 SET CHARACTER_SET_CLIENT=@OLD_CHARACTER_SET_CLIENT */;
/*!40101 SET CHARACTER_SET_RESULTS=@OLD_CHARACTER_SET_RESULTS */;
/*!40101 SET COLLATION_CONNECTION=@OLD_COLLATION_CONNECTION */;
/*!40111 SET SQL_NOTES=@OLD_SQL_NOTES */;
