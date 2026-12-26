-- yoke schema v24. スマホへの通知（DEC-20261226-phone-alerts）。
-- push_json：通知を受け取る端末の、送り先（ブラウザが作る URL と2つの鍵）と、この端末のためだけに作った署名の鍵。
-- 通知をやめる・端末を解除すると NULL に戻す。
ALTER TABLE remote_devices ADD COLUMN push_json TEXT;
