ALTER TABLE channel_models
    ADD COLUMN vision_manual_off INTEGER NOT NULL DEFAULT 0 CHECK (vision_manual_off IN (0, 1));
