const mongoose = require('mongoose');
const bcrypt = require('bcryptjs');

const addressSchema = new mongoose.Schema({
  label: { type: String, default: 'home' },
  street: String, city: String, state: String, zip: String, country: String,
  isDefault: { type: Boolean, default: false },
});

const userSchema = new mongoose.Schema({
  name: { type: String, required: true },
  email: { type: String, required: true, unique: true, lowercase: true },
  password: { type: String, required: true, minlength: 8, select: false },
  role: { type: String, enum: ['customer', 'seller', 'admin'], default: 'customer' },
  phone: String,
  avatar: String,
  addresses: [addressSchema],
  wishlist: [{ type: mongoose.Schema.Types.ObjectId, ref: 'Product' }],
  isActive: { type: Boolean, default: true },
  lastLogin: Date,
  preferences: {
    currency: { type: String, default: 'USD' },
    language: { type: String, default: 'en' },
    notifications: { email: { type: Boolean, default: true }, sms: { type: Boolean, default: false } },
  },
}, { timestamps: true });

userSchema.pre('save', async function(next) {
  if (!this.isModified('password')) return next();
  this.password = await bcrypt.hash(this.password, 12);
  next();
});

userSchema.methods.comparePassword = async function(candidatePassword) {
  return bcrypt.compare(candidatePassword, this.password);
};

userSchema.methods.getDefaultAddress = function() {
  return this.addresses.find(a => a.isDefault) || this.addresses[0] || null;
};

userSchema.methods.addAddress = async function(address) {
  if (address.isDefault) {
    this.addresses.forEach(a => { a.isDefault = false; });
  }
  this.addresses.push(address);
  await this.save();
  return this.addresses[this.addresses.length - 1];
};

userSchema.methods.toPublicJSON = function() {
  return {
    id: this._id, name: this.name, email: this.email, role: this.role,
    avatar: this.avatar, phone: this.phone, addresses: this.addresses,
    preferences: this.preferences, createdAt: this.createdAt,
  };
};

userSchema.statics.findByEmail = function(email) {
  return this.findOne({ email: email.toLowerCase() }).select('+password');
};

module.exports = mongoose.model('User', userSchema);
