ALTER TABLE gateway_keys ADD COLUMN owner_model_editable INTEGER NOT NULL DEFAULT 0
    CHECK (owner_model_editable IN (0, 1));

-- A historical admin edit could have assigned a model cap. Old audit events
-- recorded the operation but did not distinguish policy edits from status edits.
UPDATE gateway_keys
SET owner_model_editable = 1
WHERE parent_key_id IS NULL
  AND id IN (
    SELECT target_id FROM audit_events
    WHERE target_type = 'gateway_key' AND action = 'account.key_create'
  )
  AND id NOT IN (
    SELECT target_id FROM audit_events
    WHERE target_type = 'key' AND action IN ('key.update', 'key.revoke')
  );

-- Key creation and its audit event share a transaction.
CREATE TRIGGER key_models_enable_owner_edit AFTER INSERT ON audit_events
WHEN NEW.target_type = 'gateway_key' AND NEW.action = 'account.key_create'
BEGIN
    UPDATE gateway_keys SET owner_model_editable = 1
    WHERE id = NEW.target_id AND parent_key_id IS NULL;
END;

-- Missing metadata also covers admin writes from an older server after rollback.
CREATE TRIGGER key_models_retain_admin_limits AFTER INSERT ON audit_events
WHEN NEW.target_type = 'key'
 AND NEW.action IN ('key.update', 'key.revoke')
 AND CASE WHEN json_valid(NEW.metadata_json)
     THEN json_type(NEW.metadata_json, '$.model_restriction_set') IS NOT 'false'
     ELSE 1
 END
BEGIN
    UPDATE gateway_keys SET owner_model_editable = 0
    WHERE id = NEW.target_id AND owner_model_editable = 1;
END;
