const validateProduct = (data) => {
  const errors = [];
  if (!data.name || data.name.trim().length < 2) errors.push('Name must be at least 2 characters');
  if (data.price === undefined || data.price < 0) errors.push('Price must be non-negative');
  if (!data.category) errors.push('Category is required');
  if (data.stock !== undefined && data.stock < 0) errors.push('Stock cannot be negative');
  return errors;
};

const validateRegister = (data) => {
  const errors = [];
  if (!data.name || data.name.trim().length < 2) errors.push('Name must be at least 2 characters');
  if (!data.email || !/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(data.email)) errors.push('Valid email required');
  if (!data.password || data.password.length < 8) errors.push('Password must be at least 8 characters');
  return errors;
};

const validateLogin = (data) => {
  const errors = [];
  if (!data.email) errors.push('Email is required');
  if (!data.password) errors.push('Password is required');
  return errors;
};

module.exports = { validateProduct, validateRegister, validateLogin };
