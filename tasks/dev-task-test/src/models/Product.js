const mongoose = require('mongoose');

const productSchema = new mongoose.Schema({
  name: { type: String, required: true, index: true },
  description: { type: String, default: '' },
  price: { type: Number, required: true, min: 0 },
  category: { type: String, required: true, enum: ['electronics', 'clothing', 'food', 'books', 'other'] },
  stock: { type: Number, required: true, min: 0, default: 0 },
  images: [{ url: String, alt: String }],
  attributes: { type: Map, of: String },
  seller: { type: mongoose.Schema.Types.ObjectId, ref: 'User', required: true },
  rating: { average: { type: Number, default: 0 }, count: { type: Number, default: 0 } },
  isActive: { type: Boolean, default: true },
  tags: [String],
}, { timestamps: true });

productSchema.index({ category: 1, price: 1 });
productSchema.index({ name: 'text', description: 'text' });

productSchema.methods.isInStock = function() {
  return this.stock > 0;
};

productSchema.methods.decrementStock = async function(quantity) {
  if (this.stock < quantity) {
    throw new Error(`Insufficient stock: have ${this.stock}, need ${quantity}`);
  }
  this.stock -= quantity;
  await this.save();
};

productSchema.methods.addRating = async function(score) {
  const newCount = this.rating.count + 1;
  this.rating.average = ((this.rating.average * this.rating.count) + score) / newCount;
  this.rating.count = newCount;
  await this.save();
};

productSchema.statics.findByCategory = function(category, options = {}) {
  const { page = 1, limit = 20, sort = '-createdAt' } = options;
  return this.find({ category, isActive: true })
    .sort(sort)
    .skip((page - 1) * limit)
    .limit(limit)
    .populate('seller', 'name email');
};

productSchema.statics.search = function(query, options = {}) {
  const { page = 1, limit = 20 } = options;
  return this.find({ $text: { $search: query }, isActive: true })
    .sort({ score: { $meta: 'textScore' } })
    .skip((page - 1) * limit)
    .limit(limit);
};

module.exports = mongoose.model('Product', productSchema);
