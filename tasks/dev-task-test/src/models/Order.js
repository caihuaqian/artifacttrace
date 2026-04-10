const mongoose = require('mongoose');

const orderItemSchema = new mongoose.Schema({
  product: { type: mongoose.Schema.Types.ObjectId, ref: 'Product', required: true },
  name: String,
  price: { type: Number, required: true },
  quantity: { type: Number, required: true, min: 1 },
});

const orderSchema = new mongoose.Schema({
  user: { type: mongoose.Schema.Types.ObjectId, ref: 'User', required: true, index: true },
  items: [orderItemSchema],
  status: {
    type: String,
    enum: ['pending', 'confirmed', 'processing', 'shipped', 'delivered', 'cancelled', 'refunded'],
    default: 'pending',
  },
  shippingAddress: {
    street: String, city: String, state: String, zip: String, country: String,
  },
  payment: {
    method: { type: String, enum: ['credit_card', 'paypal', 'bank_transfer'] },
    transactionId: String,
    status: { type: String, enum: ['pending', 'completed', 'failed', 'refunded'], default: 'pending' },
    paidAt: Date,
  },
  subtotal: { type: Number, required: true },
  tax: { type: Number, default: 0 },
  shippingCost: { type: Number, default: 0 },
  total: { type: Number, required: true },
  notes: String,
  trackingNumber: String,
  estimatedDelivery: Date,
}, { timestamps: true });

orderSchema.index({ status: 1, createdAt: -1 });

const STATUS_TRANSITIONS = {
  pending: ['confirmed', 'cancelled'],
  confirmed: ['processing', 'cancelled'],
  processing: ['shipped', 'cancelled'],
  shipped: ['delivered'],
  delivered: ['refunded'],
  cancelled: [],
  refunded: [],
};

orderSchema.methods.canTransitionTo = function(newStatus) {
  return STATUS_TRANSITIONS[this.status]?.includes(newStatus) || false;
};

orderSchema.methods.transitionTo = async function(newStatus) {
  if (!this.canTransitionTo(newStatus)) {
    throw new Error(`Cannot transition from ${this.status} to ${newStatus}`);
  }
  this.status = newStatus;
  if (newStatus === 'cancelled' || newStatus === 'refunded') {
    const Product = mongoose.model('Product');
    for (const item of this.items) {
      await Product.findByIdAndUpdate(item.product, { $inc: { stock: item.quantity } });
    }
  }
  await this.save();
};

orderSchema.methods.calculateTotals = function() {
  this.subtotal = this.items.reduce((sum, item) => sum + item.price * item.quantity, 0);
  this.tax = Math.round(this.subtotal * 0.08 * 100) / 100;
  this.total = this.subtotal + this.tax + this.shippingCost;
};

orderSchema.statics.findByUser = function(userId, options = {}) {
  const { page = 1, limit = 10, status } = options;
  const filter = { user: userId };
  if (status) filter.status = status;
  return this.find(filter)
    .sort('-createdAt')
    .skip((page - 1) * limit)
    .limit(limit)
    .populate('items.product', 'name images');
};

orderSchema.statics.getStats = async function(startDate, endDate) {
  return this.aggregate([
    { $match: { createdAt: { $gte: startDate, $lte: endDate }, status: { $nin: ['cancelled', 'refunded'] } } },
    { $group: {
      _id: null,
      totalOrders: { $sum: 1 },
      totalRevenue: { $sum: '$total' },
      avgOrderValue: { $avg: '$total' },
    }},
  ]);
};

module.exports = mongoose.model('Order', orderSchema);
