import type { ReactNode } from "react";
import { Routes, Route, Navigate } from "react-router-dom";

import { AppHeader, CreateActionsProvider, MobileNav } from "@/components/layout";
import { Toaster } from "@/components/toaster";
import { ShortcutsProvider } from "@/components/shortcuts-provider";
import { ProjectsPage } from "@/pages/projects";
import { ProjectDetailPage } from "@/pages/project-detail";
import { AdminSyncPage } from "@/pages/admin-sync";
import { AdminTrashPage } from "@/pages/admin-trash";
import { AdminDuplicatesPage } from "@/pages/admin-duplicates";
import { AdminTagsPage } from "@/pages/admin-tags";
import { TagsPage } from "@/pages/tags";
import { CollectionsPage } from "@/pages/collections";
import { CollectionDetailPage } from "@/pages/collection-detail";
import { ProfilePage } from "@/pages/profile";
import { AdminUsersPage } from "@/pages/admin-users";
import { firstAdminSection } from "@/lib/admin";
import { useCan, type Capability } from "@/lib/auth";

/** Sends users who lack the capability back to the library (the server refuses them too). */
function Require({ capability, children }: { capability: Capability; children: ReactNode }) {
  return useCan()(capability) ? children : <Navigate to="/" replace />;
}

/** `/admin` opens the first tool the role may use; viewers have none. */
function AdminIndex() {
  return <Navigate to={firstAdminSection(useCan()) ?? "/"} replace />;
}

function App() {
  return (
    <CreateActionsProvider>
      <ShortcutsProvider>
        <div className="min-h-screen pb-20 md:pb-0">
          <AppHeader />
          <Routes>
            <Route path="/" element={<ProjectsPage />} />
            <Route path="/projects/:projectId" element={<ProjectDetailPage />} />
            <Route path="/tags" element={<TagsPage />} />
            <Route path="/collections" element={<CollectionsPage />} />
            <Route path="/collections/:collectionId" element={<CollectionDetailPage />} />
            <Route path="/profile" element={<ProfilePage />} />
            <Route path="/admin" element={<AdminIndex />} />
            <Route path="/admin/sync" element={<Require capability="admin"><AdminSyncPage /></Require>} />
            <Route path="/admin/sync/:runId" element={<Require capability="admin"><AdminSyncPage /></Require>} />
            <Route path="/admin/sync/collections/:runId" element={<Require capability="admin"><AdminSyncPage /></Require>} />
            <Route path="/admin/backup" element={<Navigate to="/admin/sync" replace />} />
            <Route path="/admin/trash" element={<Require capability="edit"><AdminTrashPage /></Require>} />
            <Route path="/admin/duplicates" element={<Require capability="edit"><AdminDuplicatesPage /></Require>} />
            <Route path="/admin/tags" element={<Require capability="admin"><AdminTagsPage /></Require>} />
            <Route path="/admin/users" element={<Require capability="admin"><AdminUsersPage /></Require>} />
            <Route path="*" element={<Navigate to="/" replace />} />
          </Routes>
          <MobileNav />
          <Toaster />
        </div>
      </ShortcutsProvider>
    </CreateActionsProvider>
  );
}

export default App;
