CREATE TABLE parent (
  a INT NOT NULL,
  b VARCHAR(20) NOT NULL,
  label VARCHAR(100) DEFAULT 'none',
  note VARCHAR(50) DEFAULT NULL,
  created DATETIME DEFAULT SYS_DATETIME,
  amount NUMERIC(12,3),
  CONSTRAINT pk_parent PRIMARY KEY (a, b)
);
CREATE TABLE child (
  id INT AUTO_INCREMENT PRIMARY KEY,
  y VARCHAR(20) NOT NULL,
  x INT NOT NULL,
  qty SMALLINT DEFAULT 1,
  descr VARCHAR(50),
  CONSTRAINT fk_child_parent FOREIGN KEY (x, y) REFERENCES parent (a, b) ON DELETE CASCADE,
  CONSTRAINT uq_child_xy UNIQUE (y, x)
);
CREATE INDEX idx_child_qty_desc ON child (qty DESC, id ASC);
CREATE INDEX idx_child_lower ON child (LOWER(y));
CREATE INDEX idx_child_filtered ON child (qty) WHERE qty > 10;
CREATE INDEX idx_child_prefix ON child (descr(5));
CREATE TABLE "Order Item" ("Select" INT, "mixed Case" CHAR(3) DEFAULT 'abc', id BIGINT NOT NULL);
CREATE VIEW v_parent AS SELECT a, b, label FROM parent WHERE a > 0;
CREATE SERIAL s_alice START WITH 100 INCREMENT BY 5 MAXVALUE 10000 NOCYCLE CACHE 10;
GRANT SELECT ON child TO bob;
GRANT SELECT ON v_parent TO bob;
