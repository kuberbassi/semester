import { useQuery } from '@tanstack/react-query';
import { notesHttp } from '@/services/notesHttp';
import { isDevTestMode, getDevInitialNotes } from '@/utils/devTestData';

export interface TodoItem {
    id: string;
    text: string;
    completed: boolean;
    subject?: string;
    exam_date?: string;
}

export interface Note {
    id: string;
    title: string;
    content: string;
    is_todo: boolean;
    todos: TodoItem[];
    is_pinned: boolean;
    is_archived: boolean;
    archive_updated_at?: string;
    created_at: string;
    updated_at: string;
    color?: string;
    category?: string;
}

export const useNotes = () => {
    return useQuery<Note[]>({
        queryKey: ['notes'],
        queryFn: async () => {
            if (isDevTestMode()) {
                const stored = localStorage.getItem('semester_dev_test_notes');
                if (stored) {
                    try { return JSON.parse(stored); } catch { /* invalid cache; initialize the default below */ }
                }
                const initial = getDevInitialNotes();
                localStorage.setItem('semester_dev_test_notes', JSON.stringify(initial));
                return initial;
            }
            const res = await notesHttp.get('/api/notes');
            return res.data?.data || [];
        },
        staleTime: 0,
        refetchOnMount: true,
    });
};
