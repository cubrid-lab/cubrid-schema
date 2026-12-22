-- Catalog probe used for docs/research/0001-catalog-visibility.md.
-- Run it once as each of dba, alice and bob after loading 01-03.
SELECT CURRENT_USER;
SELECT class_name, owner_name, class_type, is_system_class, partitioned, collation FROM db_class WHERE is_system_class = 'NO' ORDER BY owner_name, class_name;
SELECT owner_name, class_name, attr_name, def_order, data_type, prec, scale, charset, collation, default_value, is_nullable, from_class_name FROM db_attribute WHERE owner_name <> 'DBA' ORDER BY owner_name, class_name, def_order;
SELECT owner_name, class_name, index_name, is_unique, is_reverse, key_count, is_primary_key, is_foreign_key, filter_expression, have_function, status FROM db_index WHERE owner_name <> 'DBA' ORDER BY owner_name, class_name, index_name;
SELECT owner_name, class_name, index_name, key_attr_name, key_order, asc_desc, key_prefix_length, func FROM db_index_key WHERE owner_name <> 'DBA' ORDER BY owner_name, class_name, index_name, key_order;
SELECT owner_name, vclass_name, vclass_def FROM db_vclass WHERE owner_name <> 'DBA' ORDER BY 1, 2;
SELECT name, owner.name, current_val, increment_val, max_val, min_val, cyclic, started, class_name, attr_name, cached_num FROM db_serial ORDER BY 2, 1;
SELECT grantor_name, grantee_name, owner_name, object_type, object_name, auth_type, is_grantable FROM db_auth WHERE owner_name <> 'DBA' ORDER BY 1, 2, 3, 5, 6;
SELECT u.name, g.name FROM db_user u, TABLE(u.groups) AS t(g);
SHOW CREATE TABLE alice.child;
