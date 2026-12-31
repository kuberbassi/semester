import React from 'react';
import { usePageMeta } from '@/hooks/usePageMeta';
import { motion } from 'framer-motion';
import { ArrowLeft, FileText, AlertTriangle, UserCheck, XCircle, RefreshCw, Mail } from 'lucide-react';
import { useNavigate } from 'react-router-dom';

const sections = [
    {
        icon: FileText,
        title: 'Acceptance & License',
        content: 'By using Semester, you agree to these terms. Semester is open-source software licensed under AGPL-3.0-only. Third-party dependencies retain their respective licenses.'
    },
    {
        icon: UserCheck,
        title: 'Local-First Service & Sync',
        content: 'Semester tracks attendance, timetables, exams, practicals, IPU results, and study notes locally in SQLite with optional Google Drive appDataFolder sync (deterministic timestamp-based merging with tombstones). Provided "AS IS" without warranties.'
    },
    {
        icon: AlertTriangle,
        title: 'Your Responsibilities',
        content: 'Keep independent backups of critical academic records and verify official standings with your institution.',
        list: [
            'Verify attendance and exam deadlines against official college records.',
            'Ensure device clocks stay accurate when syncing across devices.',
            'Manage any API usage or quota associated with your own Gemini or Groq key.',
            'Do not distribute tampered builds claiming to be official Semester releases.',
        ]
    },
    {
        icon: XCircle,
        title: 'Third-Party Services',
        content: 'Optional integrations with Google Drive, Google Gemini, Groq, GGSIPU ExamWeb, and GitHub Releases remain subject to their own terms, quotas, and availability.'
    },
    {
        icon: RefreshCw,
        title: 'Changes to Terms',
        content: 'We may update these Terms as Semester evolves. Continued use after updates constitutes acceptance of the revised Terms published at semester.kuberbassi.com/terms/.'
    },
    {
        icon: Mail,
        title: 'Contact Us',
        content: 'Questions about these Terms? Email Kuber Bassi at me@kuberbassi.com or visit kuberbassi.com.'
    },
];

const TermsOfService: React.FC = () => {
    const navigate = useNavigate();

    usePageMeta({
        title: 'Terms of Service | Semester',
        description: 'Read the Semester terms of service. Understand your rights and responsibilities as a user.',
        indexable: false,
    });

    return (
        <div className="min-h-screen bg-background text-on-background selection:bg-primary-container selection:text-primary font-sans">
            {/* Header */}
            <div className="sticky top-0 z-30 bg-background/80 backdrop-blur-md border-b border-outline">
                <div className="max-w-7xl mx-auto px-6 py-4 flex items-center gap-4">
                    <button 
                        onClick={() => navigate(-1)} 
                        className="w-9 h-9 rounded-lg border border-outline bg-surface text-on-surface flex items-center justify-center hover:bg-surface-container transition-all cursor-pointer shadow-sm hover:scale-[1.02] active:scale-[0.98]"
                        title="Go back"
                    >
                        <ArrowLeft size={15} />
                    </button>
                    <div>
                        <h1 className="text-sm font-bold text-on-surface">Terms of Service</h1>
                        <p className="text-[10px] text-on-surface-variant/50 font-medium">Last updated: December 31, 2026</p>
                    </div>
                </div>
            </div>

            {/* Content */}
            <div className="max-w-7xl mx-auto px-6 py-12 space-y-6">
                <div className="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-3 gap-6">
                    {sections.map((section, i) => (
                        <motion.div
                            key={section.title}
                            initial={{ opacity: 0, y: 10 }}
                            animate={{ opacity: 1, y: 0 }}
                            transition={{ delay: i * 0.03, duration: 0.4 }}
                            className="rounded-xl bg-surface border border-outline p-6 shadow-[0_2px_8px_rgba(0,0,0,0.01)] dark:shadow-[0_2px_8px_rgba(0,0,0,0.2)] flex flex-col justify-between select-none"
                        >
                            <div>
                                <div className="flex items-center gap-3 mb-4">
                                    <div className="w-9 h-9 rounded-lg border border-outline bg-surface-variant flex items-center justify-center">
                                        <section.icon size={15} className="text-on-surface-variant" />
                                    </div>
                                    <h2 className="text-sm font-bold text-on-surface">{i + 1}. {section.title}</h2>
                                </div>

                                <p className="text-xs text-on-surface-variant/80 leading-relaxed select-text font-medium">{section.content}</p>

                                {section.list && (
                                    <div className="mt-4 space-y-2 select-text">
                                        {section.list.map((item) => (
                                            <div key={item} className="flex gap-3 items-center rounded-lg border border-outline bg-surface-variant/20 p-3">
                                                <div className="w-1.5 h-1.5 rounded-full bg-on-surface-variant/30 flex-shrink-0" />
                                                <span className="text-xs text-on-surface-variant/75 font-medium">{item}</span>
                                            </div>
                                        ))}
                                    </div>
                                )}
                            </div>
                        </motion.div>
                    ))}
                </div>

                {/* Disclaimer */}
                <div className="rounded-xl bg-amber-500/[0.02] dark:bg-amber-500/[0.04] border border-amber-500/15 p-6 text-center select-none">
                    <p className="text-xs font-semibold text-amber-700 dark:text-amber-400 leading-relaxed">
                        By using Semester, you acknowledge that you have read, understood, and agree to these Terms of Service.
                    </p>
                </div>
            </div>
        </div>
    );
};

export default TermsOfService;

