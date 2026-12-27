#if os(iOS)
import ScolIACore
import SwiftUI

/// Note de service (lot AN10), miroir de `NoteService.kt` : rédiger, voir qui recevra, publier après confirmation.
struct EcranNoteService: View {
    let modele: AppModele
    @State private var titre = ""
    @State private var corps = ""
    @State private var choix: Set<String> = []
    @State private var brouillon: String?
    @State private var apercu: ApercuNote?
    @State private var confirmer = false
    @State private var envoi = false
    @State private var tente = false
    @State private var erreur: String?
    @State private var publiee = false

    var body: some View {
        Form {
            if publiee { Text("Note publiée.") }
            Section {
                TextField("Titre", text: $titre)
                TextField("Texte", text: $corps, axis: .vertical).lineLimit(6...)
            }
            .disabled(envoi)
            Section("Public") {
                ForEach(NoteService.publics, id: \.type) { p in
                    Toggle(p.libelle, isOn: Binding(
                        get: { choix.contains(p.type) },
                        set: { _ in choix = NoteService.basculer(choix, p.type) }
                    ))
                }
            }
            .disabled(envoi)
            Section {
                if tente, let manque = NoteService.erreur(titre: titre, corps: corps, choix: choix) { MessageErreur(texte: manque) }
                if let erreur { MessageErreur(texte: erreur) }
                Button("Voir les destinataires") { Task { await previsualiser() } }.disabled(envoi)
                if let a = apercu {
                    Text(NoteService.resume(a))
                    Button("Publier") { confirmer = true }.disabled(envoi || a.nbDestinataires == 0)
                }
            }
        }
        .navigationTitle("Note de service")
        .masqueSiCapture()
        .onChange(of: titre) { _, v in modifie(!v.isEmpty) }
        .onChange(of: corps) { _, v in modifie(!v.isEmpty) }
        .onChange(of: choix) { _, v in modifie(!v.isEmpty) }
        .confirmationDialog("Publier la note ?", isPresented: $confirmer, titleVisibility: .visible) {
            Button("Confirmer") { Task { await publier() } }
            Button("Annuler", role: .cancel) {}
        } message: {
            if let a = apercu { Text("\(titre) — \(NoteService.resume(a))") }
        }
    }

    /// Tout changement périme l'aperçu ; la remise à zéro après publication garde le message de succès.
    private func modifie(_ saisie: Bool) {
        apercu = nil
        if saisie { publiee = false }
    }

    @MainActor
    private func previsualiser() async {
        tente = true
        guard NoteService.erreur(titre: titre, corps: corps, choix: choix) == nil else { return }
        await lancer {
            let existant = brouillon
            let t = titre, c = corps, p = choix
            let note = try await modele.cles.executer(NoteService.intention(existant, titre: t, corps: c, choix: p)) { (k: String) async throws -> BrouillonNote in
                if let id = existant {
                    return try await modele.client!.modifierNoteService(id, titre: t, corps: c, choix: p, cle: k)
                }
                return try await modele.client!.creerNoteService(titre: t, corps: c, choix: p, cle: k)
            }
            brouillon = note.id
            apercu = try await modele.client!.apercuNoteService(note.id)
        }
    }

    @MainActor
    private func publier() async {
        guard let id = brouillon, let a = apercu else { return }
        await lancer {
            do {
                _ = try await modele.cles.executer("note-publier:\(id):\(a.empreinte):\(a.nbDestinataires)") { (k: String) async throws -> BrouillonNote in
                    try await modele.client!.publierNoteService(id, a, cle: k)
                }
            } catch {
                // Aperçu périmé ou refus : à refaire avant de publier.
                apercu = nil
                throw error
            }
            titre = ""
            corps = ""
            choix = []
            brouillon = nil
            apercu = nil
            tente = false
            publiee = true
        }
    }

    @MainActor
    private func lancer(_ bloc: () async throws -> Void) async {
        envoi = true
        erreur = nil
        defer { envoi = false }
        do {
            try await bloc()
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            modele.miseAJourRequise = m
        } catch {
            erreur = error.localizedDescription
        }
    }
}

/// Écran du module (registre).
let ecranNoteService = EcranDeclare(.noteService) { EcranNoteService(modele: $0.modele) }
#endif
