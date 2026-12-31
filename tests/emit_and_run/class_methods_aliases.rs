//! A class method that `class_methods do` or `module ClassMethods` makes with `alias`, `alias_method` or `attr_*`
//! reaches the includer
//! as a `def` does.

use super::emit_and_run;
use emit_and_run::real_blog;
use roundhouse::project::BuildTarget;

const BLOCK: &str = r#"module Sized
  extend ActiveSupport::Concern

  class_methods do
    def size(value = nil)
      @size = value if value
      @size
    end
    alias_method :size=, :size
    alias extent size
    attr_accessor :color
  end
end
"#;

const MODULE: &str = r#"module Weighed
  extend ActiveSupport::Concern

  module ClassMethods
    def weight(value = nil)
      @weight = value if value
      @weight
    end
    alias_method :weight=, :weight
    attr_writer :unit
    attr_reader :unit
  end
end
"#;

const PARCEL: &str = r#"class Parcel
  include Sized
  include Weighed
end
"#;

const SCRIPT: &str = r#"
Parcel.size = 3
raise "size #{Parcel.extent}" unless Parcel.extent == 3
Parcel.color = "red"
raise "color #{Parcel.color}" unless Parcel.color == "red"
Parcel.weight = 4
raise "weight #{Parcel.weight}" unless Parcel.weight == 4
Parcel.unit = "kg"
raise "unit #{Parcel.unit}" unless Parcel.unit == "kg"
puts "aliases passed"
"#;

#[test]
fn a_class_method_made_without_def_reaches_the_includer() {
    let run = real_blog()
        .write("app/models/sized.rb", BLOCK)
        .write("app/models/weighed.rb", MODULE)
        .write("app/models/parcel.rb", PARCEL)
        .run_ruby(SCRIPT);
    run.assert_passes();
    assert!(run.stdout.contains("aliases passed"), "{}", run.stdout);
}

/// Ruby's alias looks `super` up by the original's name, which the copy no longer carries.
#[test]
fn an_alias_of_a_class_method_calling_super_is_reported() {
    for alias in ["alias total size", "alias_method :total, :size"] {
        let counted = format!("module Counted\n  extend ActiveSupport::Concern\n\n  class_methods do\n    def size\n      super + 1\n    end\n    {alias}\n  end\nend\n");
        let (_, errors) = real_blog()
            .write("app/models/counted.rb", &counted)
            .write("app/models/parcel.rb", "class Parcel\n  include Counted\nend\n")
            .emit(BuildTarget::Ruby);
        assert!(errors.iter().any(|e| e.contains("alias of a class method that calls `super`")), "{alias}: {errors:#?}");
    }
}
