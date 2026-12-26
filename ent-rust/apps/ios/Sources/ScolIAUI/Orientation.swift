#if os(iOS)
import ScolIACore
import SwiftUI

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

let ecranOrientation = EcranDeclare(.orientation) { EcranOrientation(modele: $0.modele, profil: $0.espace.profil, eleveId: $0.me.eleveId) }

/// Orientation (socle 37) : l'élève, ou la famille pour chacun de ses enfants, suit la rencontre obligatoire et les
/// entretiens d'orientation. Les points abordés ne sont jamais montrés ; les suites seulement si l'équipe les a partagées.
/// Écritures : la famille confirme la date proposée ou la décline avec un motif ; l'élève écrit dans son carnet (le serveur juge). Les fiches de dialogue (vœux, signature, décision) sont en tête. 403 et 404 sans oracle.
struct EcranOrientation: View {
    let modele: AppModele
    let profil: Profil
    let eleveId: String?

    var body: some View {
        List {
            SectionFichesDialogue(modele: modele)
            if profil == .famille {
                AvecEnfants(modele: modele) { SuiviOrientation(modele: modele, profil: profil, eleve: $0.id) }
            } else if let id = eleveId {
                SuiviOrientation(modele: modele, profil: profil, eleve: id)
            } else {
                Text("Aucun suivi d'orientation pour ce compte.")
            }
        }
        .navigationTitle("Orientation")
    }
}

private struct SuiviOrientation: View {
    let modele: AppModele
    let profil: Profil
    let eleve: String
    @State private var version = 0

    var body: some View {
        Section("Rencontre obligatoire") {
            Chargeur(modele: modele, cle: "orientation-rencontres-\(eleve)-\(version)", charger: {
                do { return direct(try await modele.client!.rencontresOrientation(eleve)) }
                catch ErreurApi.interdit { return direct([RencontreOrientation]()) }
                catch ErreurApi.introuvable { return direct([RencontreOrientation]()) }
            }) { liste, _ in
                if liste.isEmpty { Text("Aucune rencontre prévue.") }
                ForEach(liste) { r in
                    Ligne(titre: Orientation.libelleRencontre(r.etat),
                          detail: [(r.faiteLe ?? r.prevueLe).map { dateFr($0) }, r.motif].compactMap { $0 }.filter { !$0.isEmpty }.joined(separator: " — "))
                    if Orientation.repondable(r, profil: profil) {
                        ReponseRencontre(modele: modele, rencontre: r) { version += 1 }
                    }
                }
            }
        }
        Section("Entretiens d'orientation") {
            Chargeur(modele: modele, cle: "orientation-entretiens-\(eleve)", charger: {
                do { return direct(try await modele.client!.entretiensOrientation(eleve)) }
                catch ErreurApi.interdit { return direct([EntretienOrientation]()) }
                catch ErreurApi.introuvable { return direct([EntretienOrientation]()) }
            }) { liste, _ in
                if liste.isEmpty { Text("Aucun entretien.") }
                ForEach(liste) { e in
                    Ligne(titre: e.motif,
                          detail: [(e.tenuLe ?? e.prevuLe).map { dateFr($0) }, e.lieu, Orientation.suitesVisibles(e).map { "Suites : \($0)" }]
                              .compactMap { $0 }.filter { !$0.isEmpty }.joined(separator: " — "),
                          droite: Orientation.libelleEntretien(e.etat))
                }
            }
        }
        Section("Carnet d'orientation") {
            Chargeur(modele: modele, cle: "orientation-carnet-\(eleve)-\(version)", charger: {
                do { return direct(try await modele.client!.carnetOrientation(profil == .eleve ? nil : eleve)) }
                catch ErreurApi.interdit { return direct([EntreeCarnetOrientation]()) }
                catch ErreurApi.introuvable { return direct([EntreeCarnetOrientation]()) }
            }) { liste, _ in
                if liste.isEmpty { Text(profil == .eleve ? "Ton carnet est vide." : "Aucune entrée partagée avec la famille.") }
                ForEach(liste) { c in
                    Ligne(titre: c.titre,
                          detail: [Orientation.libelleNatureCarnet(c.nature), Orientation.libelleVisibiliteCarnet(c.visibilite), c.contenu]
                              .compactMap { $0 }.filter { !$0.isEmpty }.joined(separator: " — "))
                    ForEach(c.commentaires) { Text("« \($0.texte) »").foregroundStyle(.secondary) }
                }
            }
        }
        if profil == .eleve {
            NouvelleEntreeCarnetVue(modele: modele) { version += 1 }
        }
    }
}

/// L'élève écrit dans son carnet : nature, visibilité (préréglée « équipe »), titre, contenu. Clé d'idempotence par saisie.
private struct NouvelleEntreeCarnetVue: View {
    let modele: AppModele
    let apres: () -> Void
    @State private var nature = "reflexion"
    @State private var visibilite = "partagee_equipe"
    @State private var titre = ""
    @State private var contenu = ""
    @State private var envoi = false
    @State private var erreur: String?

    var body: some View {
        Section("Ajouter à mon carnet") {
            if let erreur { Text(erreur).foregroundStyle(.red) }
            Picker("Nature", selection: $nature) {
                ForEach(Orientation.naturesCarnet, id: \.code) { Text($0.libelle).tag($0.code) }
            }
            TextField("Titre", text: $titre)
            TextField("Ce que je veux noter (facultatif)", text: $contenu, axis: .vertical).lineLimit(3...10)
            Picker("Visible par", selection: $visibilite) {
                ForEach(Orientation.visibilitesCarnet, id: \.code) { Text($0.libelle).tag($0.code) }
            }
            Button("Ajouter") { Task { await envoyer() } }
                .disabled(envoi || !Orientation.entreeValide(titre: titre, contenu: contenu))
        }
    }

    @MainActor
    private func envoyer() async {
        envoi = true
        erreur = nil
        defer { envoi = false }
        let t = titre.trimmingCharacters(in: .whitespacesAndNewlines)
        let c = contenu.trimmingCharacters(in: .whitespacesAndNewlines)
        let entree = NouvelleEntreeCarnet(nature: nature, titre: t, contenu: c.isEmpty ? nil : c, visibilite: visibilite)
        do {
            _ = try await modele.cles.executer("orientation-carnet:\(nature):\(visibilite):\(t):\(c)") { (k: String) async throws -> Bool in
                try await modele.client!.ecrireCarnetOrientation(entree, cle: k)
                return true
            }
            titre = ""; contenu = ""
            apres()
        } catch {
            switch error {
            case ErreurApi.nonAuthentifie: modele.sessionPerdue()
            case ErreurApi.appliTropAncienne(let m): modele.miseAJourRequise = m
            case ErreurApi.horsLigne: erreur = "Pas de réseau : ton entrée n'est pas partie. Réessaie, elle ne sera pas enregistrée deux fois."
            default: erreur = error.localizedDescription
            }
        }
    }
}

/// Confirmer la date proposée, ou la décliner : le refus demande un motif. Clé d'idempotence par rencontre et par réponse.
private struct ReponseRencontre: View {
    let modele: AppModele
    let rencontre: RencontreOrientation
    let apres: () -> Void
    @State private var refus = false
    @State private var motif = ""
    @State private var envoi = false
    @State private var erreur: String?

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            if let erreur { Text(erreur).foregroundStyle(.red) }
            HStack {
                Button("Je confirme") { Task { await envoyer(accepte: true) } }
                Button("Cette date ne convient pas") { refus.toggle() }
            }
            .buttonStyle(.bordered)
            .disabled(envoi)
            if refus {
                TextField("Pourquoi (obligatoire)", text: $motif, axis: .vertical)
                Button("Envoyer mon refus") { Task { await envoyer(accepte: false) } }
                    .buttonStyle(.borderedProminent)
                    .disabled(envoi || !Orientation.motifValide(motif))
            }
        }
    }

    @MainActor
    private func envoyer(accepte: Bool) async {
        envoi = true
        erreur = nil
        defer { envoi = false }
        do {
            _ = try await modele.cles.executer("orientation-rencontre:\(rencontre.id):\(accepte ? "oui" : "non")") { (k: String) async throws -> Bool in
                try await modele.client!.repondreRencontreOrientation(rencontre.id, accepte: accepte, motif: accepte ? nil : motif, cle: k)
                return true
            }
            apres()
        } catch {
            switch error {
            case ErreurApi.nonAuthentifie: modele.sessionPerdue()
            case ErreurApi.appliTropAncienne(let m): modele.miseAJourRequise = m
            case ErreurApi.horsLigne: erreur = "Pas de réseau : ta réponse n'est pas partie. Réessaie, elle ne sera pas envoyée deux fois."
            default: erreur = error.localizedDescription
            }
        }
    }
}
#endif
