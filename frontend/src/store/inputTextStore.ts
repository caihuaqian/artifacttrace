//! Input text store - 保存输入框内容，切换组件时保持
//!
//! 按 taskId 存储，支持多任务输入内容独立保存

import { create } from 'zustand';

interface InputTextState {
  // 按 taskId 存储输入内容
  inputTexts: Record<string, string>;

  // Actions
  getInputText: (taskId: string) => string;
  setInputText: (taskId: string, text: string) => void;
  clearInputText: (taskId: string) => void;
}

export const useInputTextStore = create<InputTextState>((set, get) => ({
  inputTexts: {},

  getInputText: (taskId: string) => {
    return get().inputTexts[taskId] || '';
  },

  setInputText: (taskId: string, text: string) => {
    set((state) => ({
      inputTexts: {
        ...state.inputTexts,
        [taskId]: text,
      },
    }));
  },

  clearInputText: (taskId: string) => {
    set((state) => {
      const newInputTexts = { ...state.inputTexts };
      delete newInputTexts[taskId];
      return { inputTexts: newInputTexts };
    });
  },
}));