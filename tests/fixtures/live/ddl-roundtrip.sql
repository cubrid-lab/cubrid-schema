-- Objects owned by erin for the DDL export round trip in tests/live.rs.
-- Run as erin. The test drops and re-creates them, so keep them out of
-- the shared alice/bob/carol fixture.
CREATE SERIAL s_erin START WITH 7 INCREMENT BY 3 MINVALUE 7 MAXVALUE 700 CYCLE CACHE 5;
CREATE TABLE account (
  region CHAR(2) NOT NULL,
  num INT NOT NULL,
  title VARCHAR(40) DEFAULT 'it''s new',
  opened DATETIME DEFAULT SYS_DATETIME,
  balance NUMERIC(10,2) DEFAULT 0,
  flags BIT(8),
  CONSTRAINT pk_account PRIMARY KEY (region, num)
);
CREATE TABLE entry (
  id BIGINT AUTO_INCREMENT PRIMARY KEY,
  acct_num INT NOT NULL,
  acct_region CHAR(2) NOT NULL,
  amount DOUBLE NOT NULL,
  memo VARCHAR(200),
  CONSTRAINT fk_entry_account FOREIGN KEY (acct_region, acct_num) REFERENCES account (region, num) ON DELETE RESTRICT
);
CREATE INDEX idx_entry_amount ON entry (amount DESC, id);
CREATE INDEX idx_entry_memo ON entry (memo(10));
CREATE INDEX idx_entry_big ON entry (acct_num) WHERE amount > 1000;
CREATE UNIQUE INDEX uq_entry_memo ON entry (memo DESC, id);
CREATE TABLE "Ping Pong" (id INT PRIMARY KEY, other INT);
CREATE TABLE pong (id INT PRIMARY KEY, other INT);
ALTER TABLE "Ping Pong" ADD CONSTRAINT fk_ping FOREIGN KEY (other) REFERENCES pong (id);
ALTER TABLE pong ADD CONSTRAINT fk_pong FOREIGN KEY (other) REFERENCES "Ping Pong" (id);
CREATE VIEW v_balance AS SELECT region, num, balance FROM account WHERE balance > 0;
CREATE VIEW v_rich AS SELECT region, num FROM v_balance WHERE balance > 100;
