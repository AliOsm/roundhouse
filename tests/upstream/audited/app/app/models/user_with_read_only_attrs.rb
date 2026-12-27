class UserWithReadOnlyAttrs < ApplicationRecord
  self.table_name = "users"
  audited
end
