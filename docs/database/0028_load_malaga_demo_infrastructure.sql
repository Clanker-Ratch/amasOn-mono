-- =====================================================================
-- amasOn: Malaga infrastructure for the 18-shipment demonstration (#594).
-- DEV only. Repeatable; creates no customer, seller, product, order or parcel.
-- Reuse the first active base (the route planner chooses it by ID), keeping
-- its ID, vehicles and sectors. If none is active, reuse the Malaga base or
-- create it. The two requested addresses are mapped to their OpenStreetMap
-- building centres (ways 661438298 and 198681534 respectively).
-- New demo accounts use the existing logistics account's password hash,
-- as in 0008. Existing account passwords and Madrid demo rows are preserved.
-- Rollback: restore the pre-script backup, including the previous base address.
-- Execute with stop on error. Any SQL error rolls back all data changes.
-- =====================================================================

DELIMITER $$
BEGIN NOT ATOMIC
  DECLARE v_admin INT;
  DECLARE v_department INT;
  DECLARE v_driver_role INT;
  DECLARE v_password_hash VARCHAR(255);
  DECLARE v_base INT;
  DECLARE v_leo INT;
  DECLARE v_point INT;
  DECLARE v_parcel_price INT;
  DECLARE EXIT HANDLER FOR SQLEXCEPTION
  BEGIN
    ROLLBACK;
    RESIGNAL;
  END;

  START TRANSACTION;
  SET v_admin = (SELECT MIN(id) FROM dev_app_user WHERE type='admin' AND active=1);
  SET v_department = (SELECT id FROM dev_department WHERE name='Logística');
  SET v_driver_role = (SELECT id FROM dev_role WHERE department_id=v_department AND name='Repartidor');
  SET v_password_hash = (SELECT password_hash FROM dev_app_user WHERE email='logistica@amason.com');
  IF v_admin IS NULL OR v_department IS NULL OR v_driver_role IS NULL OR v_password_hash IS NULL THEN
    SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT='Missing administrator, logistics account, department or driver role';
  END IF;
  IF NOT EXISTS (SELECT 1 FROM dev_role_permission rp JOIN dev_permission p ON p.id=rp.permission_id
                 WHERE rp.role_id=v_driver_role AND p.code='routes.drive') THEN
    SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT='The driver role must have routes.drive';
  END IF;

  -- The existing Madrid demo can continue using its vehicles and point IDs.
  SET v_base = (SELECT MIN(id) FROM dev_warehouse WHERE active=1);
  IF v_base IS NULL THEN
    SET v_base = (SELECT id FROM dev_warehouse WHERE name='amaSón Málaga');
  END IF;
  IF v_base IS NULL THEN
    INSERT INTO dev_warehouse (name,address,postal_code,city,latitude,longitude,active)
    VALUES ('amaSón Málaga','Avenida de José Ortega y Gasset 201','29006','Málaga',36.706040,-4.460070,1);
    SET v_base = LAST_INSERT_ID();
  ELSE
    IF NOT EXISTS (SELECT 1 FROM dev_warehouse WHERE name='amaSón Málaga' AND id<>v_base) THEN
      UPDATE dev_warehouse SET name='amaSón Málaga' WHERE id=v_base;
    END IF;
    UPDATE dev_warehouse SET address='Avenida de José Ortega y Gasset 201',
      postal_code='29006',city='Málaga',latitude=36.706040,longitude=-4.460070,active=1
    WHERE id=v_base;
  END IF;

  -- Only dedicated demo identifiers are used. Fail on an account of another type.
  IF EXISTS (SELECT 1 FROM dev_app_user WHERE email IN
      ('demo.malaga.leo@amason.com','demo.malaga.repartidor1@amason.com','demo.malaga.repartidor2@amason.com')
      AND type<>'employee') THEN
    SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT='Malaga demo email already belongs to a non-employee';
  END IF;

  INSERT INTO dev_app_user (email,password_hash,name,last_name,type,department_id)
  VALUES
    ('demo.malaga.leo@amason.com',v_password_hash,'Leo','Marín','employee',NULL),
    ('demo.malaga.repartidor1@amason.com',v_password_hash,'Malaga Driver','One','employee',v_department),
    ('demo.malaga.repartidor2@amason.com',v_password_hash,'Malaga Driver','Two','employee',v_department)
  ON DUPLICATE KEY UPDATE active=1;

  SET v_leo = (SELECT id FROM dev_app_user WHERE email='demo.malaga.leo@amason.com');
  IF (SELECT COUNT(*) FROM dev_pickup_point WHERE name='Punto Faro' OR code='P-DEMO-MALAGA-FARO') > 1
     OR EXISTS (SELECT 1 FROM dev_pickup_point WHERE (name='Punto Faro' OR code='P-DEMO-MALAGA-FARO')
                 AND (type<>'own' OR collaborator_id IS NOT NULL OR (user_id IS NOT NULL AND user_id<>v_leo)))
     OR EXISTS (SELECT 1 FROM dev_pickup_point WHERE user_id=v_leo
                 AND name<>'Punto Faro' AND NOT (code <=> 'P-DEMO-MALAGA-FARO')) THEN
    SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT='Punto Faro or Leo is already linked to another pickup point account';
  END IF;

  SET v_point = (SELECT id FROM dev_pickup_point WHERE name='Punto Faro' OR code='P-DEMO-MALAGA-FARO');
  IF v_point IS NULL THEN
    INSERT INTO dev_pickup_point (name,type,code,email,address,postal_code,city,latitude,longitude,capacity,user_id,created_by)
    VALUES ('Punto Faro','own','P-DEMO-MALAGA-FARO','demo.malaga.leo@amason.com',
            'Plaza Blas Infante 1','29620','Torremolinos',36.621360,-4.507670,100,v_leo,v_admin);
    SET v_point = LAST_INSERT_ID();
  ELSE
    UPDATE dev_pickup_point SET name='Punto Faro',code=COALESCE(code,'P-DEMO-MALAGA-FARO'),
      address='Plaza Blas Infante 1',postal_code='29620',city='Torremolinos',
      latitude=36.621360,longitude=-4.507670,user_id=v_leo,active=1
    WHERE id=v_point;
  END IF;
  INSERT INTO dev_pickup_point_hours (pickup_point_id,weekday,opens_at,closes_at)
  SELECT v_point,d.weekday,'09:00:00','20:00:00'
  FROM (SELECT 1 AS weekday UNION ALL SELECT 2 UNION ALL SELECT 3 UNION ALL SELECT 4
        UNION ALL SELECT 5 UNION ALL SELECT 6) d
  ON DUPLICATE KEY UPDATE pickup_point_id=dev_pickup_point_hours.pickup_point_id;

  -- Drivers have the same permission-bearing role as the Madrid demo driver.
  UPDATE dev_app_user SET department_id=v_department WHERE email IN
    ('demo.malaga.repartidor1@amason.com','demo.malaga.repartidor2@amason.com') AND NOT (department_id <=> v_department);
  INSERT INTO dev_user_role (user_id,role_id,assigned_by)
  SELECT id,v_driver_role,v_admin FROM dev_app_user WHERE email IN
    ('demo.malaga.repartidor1@amason.com','demo.malaga.repartidor2@amason.com')
  ON DUPLICATE KEY UPDATE user_id=dev_user_role.user_id;
  INSERT INTO dev_driver (user_id,available)
  SELECT id,1 FROM dev_app_user WHERE email IN
    ('demo.malaga.repartidor1@amason.com','demo.malaga.repartidor2@amason.com')
  ON DUPLICATE KEY UPDATE available=1,unavailable_reason=NULL;
  INSERT INTO dev_driver_license (driver_id,license)
  SELECT d.id,'B' FROM dev_driver d JOIN dev_app_user u ON u.id=d.user_id WHERE u.email IN
    ('demo.malaga.repartidor1@amason.com','demo.malaga.repartidor2@amason.com')
  ON DUPLICATE KEY UPDATE driver_id=dev_driver_license.driver_id;

  INSERT INTO dev_vehicle_type (type,required_license) VALUES ('van','B')
  ON DUPLICATE KEY UPDATE type=dev_vehicle_type.type;
  INSERT INTO dev_vehicle_model (make,model) VALUES ('Ford','Transit'),('Renault','Master')
  ON DUPLICATE KEY UPDATE make=dev_vehicle_model.make;
  IF EXISTS (SELECT 1 FROM dev_vehicle WHERE plate_number IN ('MAL-DEMO1','MAL-DEMO2')
             AND NOT (notes <=> 'Malaga demo vehicle')) THEN
    SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT='A Malaga demo vehicle plate is already used by another vehicle';
  END IF;
  INSERT INTO dev_vehicle (plate_number,type,model_id,max_load_kg,max_volume_m3,status,notes,warehouse_id)
  VALUES ('MAL-DEMO1','van',(SELECT id FROM dev_vehicle_model WHERE make='Ford' AND model='Transit'),
          1200,11,'active','Malaga demo vehicle',v_base),
         ('MAL-DEMO2','van',(SELECT id FROM dev_vehicle_model WHERE make='Renault' AND model='Master'),
          1300,12,'active','Malaga demo vehicle',v_base)
  ON DUPLICATE KEY UPDATE status='active',warehouse_id=VALUES(warehouse_id);

  -- Existing rates keep their priority for the Madrid E2E. Add higher-priced
  -- fallback parcel rates for the larger demo packages (8.6 kg, 60 x 40 x 35 cm).
  SET v_parcel_price = GREATEST(1200, COALESCE((SELECT MAX(price_cents) FROM dev_rate
    WHERE type='parcel' AND active=1 AND name NOT IN ('Malaga demo parcel 10 kg','Malaga demo parcel 15 kg')),0)+100);
  INSERT INTO dev_rate (type,name,max_weight_g,max_length_cm,max_width_cm,max_height_cm,price_cents)
  SELECT 'letter','Malaga demo letter',500,NULL,NULL,NULL,190 FROM DUAL
  WHERE NOT EXISTS (SELECT 1 FROM dev_rate WHERE type='letter' AND active=1);
  INSERT INTO dev_rate (type,name,max_weight_g,max_length_cm,max_width_cm,max_height_cm,price_cents)
  SELECT 'parcel','Malaga demo parcel 10 kg',10000,60,40,35,v_parcel_price FROM DUAL
  WHERE NOT EXISTS (SELECT 1 FROM dev_rate WHERE name='Malaga demo parcel 10 kg');
  INSERT INTO dev_rate (type,name,max_weight_g,max_length_cm,max_width_cm,max_height_cm,price_cents)
  SELECT 'parcel','Malaga demo parcel 15 kg',15000,80,60,50,v_parcel_price+300 FROM DUAL
  WHERE NOT EXISTS (SELECT 1 FROM dev_rate WHERE name='Malaga demo parcel 15 kg');
  UPDATE dev_rate SET active=1,max_weight_g=10000,max_length_cm=60,max_width_cm=40,max_height_cm=35
  WHERE type='parcel' AND name='Malaga demo parcel 10 kg';
  UPDATE dev_rate SET active=1,max_weight_g=15000,max_length_cm=80,max_width_cm=60,max_height_cm=50
  WHERE type='parcel' AND name='Malaga demo parcel 15 kg';

  COMMIT;
END$$
DELIMITER ;
