def self.all = Relation.new([], [])
def self.where(conditions = :chain) = all.where(conditions)
def self.find(id = nil, &block) = all.find(id, &block)
def self.find_by(conditions) = all.find_by(conditions)
def self.find_by!(conditions) = all.find_by!(conditions)
def self.find_by_id(id) = all.find_by_id(id)
def self.order(*keys) = all.order(*keys)
def self.ways(keys, asked)
  raise ArgumentError, "The method .#{asked}() must contain arguments." if keys.empty?
  keys = keys.reject { |key| key.blank? }
  first = keys.first
  if first.is_a?(String)
    return first.split(", ").map { |key| [key.split(/\W+/).first.to_s, key.split(/\W+/)[1].to_s] }.reverse
  end
  keys.reverse.map { |key| key.is_a?(Hash) ? [key.keys.first.to_s, key.values.first.to_s] : [key.to_s, ""] }
end
def self.pluck(name, *more) = all.pluck(name, *more)
def self.pick(name, *more) = all.pick(name, *more)
def self.ids = rows.map { |row| row.id }
def self.count(&block) = all.count(&block)
def self.first = rows.first
def self.last = rows.last
def self.sample = rows.sample
def self.find_each(&block) = rows.each(&block)
def self.exists?(asked = :none)
  return !rows.empty? if asked == :none
  return false if asked.nil? || asked == false
  return !all.where(asked).empty? if asked.is_a?(Hash)
  id = asked.is_a?(__CLASS__) ? asked.id : asked
  rows.any? { |row| row.id.to_s == id.to_s }
end
def self.primary_key = "id"
def new_record? = !self.class.rows.include?(self)
def persisted? = self.class.rows.any? { |row| row.id == id }
def to_param = id.nil? ? nil : id.to_s
def ==(other) = other.instance_of?(self.class) && !id.nil? && id == other.id
def eql?(other) = self == other
def hash = id.hash
def quoted_id = id
def [](name) = name.is_a?(Symbol) ? read_attribute(name) : nil
def _read_attribute(name) = read_attribute(name)
def meets?(condition)
  constraints = condition.constraints
  return true if constraints.nil?
  return constraints.none? { |name, expected| ActiveHash::Condition.meets?(read_attribute(name), expected) } if condition.inverted
  constraints.all? { |name, expected| ActiveHash::Condition.meets?(read_attribute(name), expected) }
end
class Relation
  include Enumerable
  def initialize(conditions, keys, from = nil)
    @conditions = conditions
    @keys = keys
    @from = from
    @records = nil
  end
  def from = @from || __CLASS__.rows
  def records
    @records ||= sorted(from.select { |row| @conditions.all? { |condition| row.meets?(condition) } })
  end
  def sorted(found)
    @keys.each do |name, way|
      down = way.upcase == "DESC"
      found = found.sort { |a, b| down ? b.read_attribute(name) <=> a.read_attribute(name) : a.read_attribute(name) <=> b.read_attribute(name) }
    end
    found
  end
  def each(&block)
    return records.each if block.nil?
    records.each(&block)
    self
  end
  def where(conditions = :chain)
    return WhereChain.new(self) if conditions == :chain
    add(conditions, false, Relation.new(@conditions, @keys, @from))
  end
  def add(conditions, inverted, to)
    @conditions << ActiveHash::Condition.new(conditions, inverted)
    to
  end
  def order(*keys) = Relation.new(@conditions, @keys + __CLASS__.ways(keys, "order"), @from)
  def reorder(*keys) = Relation.new(@conditions, __CLASS__.ways(keys, "order"), @from)
  def invert_where
    @conditions.each { |condition| condition.invert! }
    Relation.new(@conditions, @keys, @from)
  end
  def or(other)
    raise ArgumentError, "or() expects an ActiveHash::Relation" unless other.is_a?(Relation)
    Relation.new([], @keys, (records + other.records).uniq { |row| row.id })
  end
  def find_by(conditions) = where(conditions).first
  def find_by!(conditions) = find_by(conditions) || raise(ActiveHash::RecordNotFound.new("Couldn't find __CLASS__", "__CLASS__"))
  def find_by_id(id) = from.find { |row| row.id.to_s == id.to_s && @conditions.all? { |condition| row.meets?(condition) } }
  def find(id = nil, &block)
    return records.find(&block) if id.nil? && !block.nil?
    raise(ActiveHash::RecordNotFound.new("Couldn't find __CLASS__ without an ID", "__CLASS__", "id")) if id.nil?
    find_by_id(id) || raise(ActiveHash::RecordNotFound.new("Couldn't find __CLASS__ with ID=#{id}", "__CLASS__", "id", id))
  end
  def pluck(name, *more)
    return records.map { |row| row._answer_of(name) } if more.empty?
    records.map { |row| [name, *more].map { |one| row._answer_of(one) } }
  end
  def pick(name, *more) = pluck(name, *more).first
  def ids = records.map { |row| row.id }
  def to_a = records.dup
  def to_ary = records.dup
  def size = records.length
  def length = records.length
  def count(&block)
    return records.length if block.nil?
    records.count(&block)
  end
  def empty? = records.empty?
  def exists? = !records.empty?
  def find_each(&block) = each(&block)
  def second = records[1]
  def third = records[2]
  def first = records.first
  def last = records.last
  def sample = records.sample
  def ==(other) = records == other.to_a
end
class WhereChain
  def initialize(relation)
    @relation = relation
  end
  def not(conditions) = @relation.add(conditions, true, @relation)
end
