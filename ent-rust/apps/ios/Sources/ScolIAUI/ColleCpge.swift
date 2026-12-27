#if os(iOS)
import ScolIACore
import SwiftUI

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

/// Déclaration de l'écran du module « Mes colles » (une ligne dans `RegistreEcrans`).
let ecranColles = EcranDeclare(.colles) { EcranColles(modele: $0.modele) }

/// Mes colles (socle 51, PBA4), miroir de `ColleCpge.kt` : les colles du jour du colleur, les élèves du trinôme et leur note
/// (0 à 20, ou absent). Le serveur juge tout. Aucun cache hors ligne : une coupure empêche l'action et le dit. Le report d'une
/// colle se fait sur le web.
struct EcranColles: View {
    let modele: AppModele
    @State private var choisie: ColleDuJour?
    @State private var aujourdhui = ColleCpge.aujourdhui()
    @State private var jour = ColleCpge.aujourdhui()

    var body: some View {
        Group {
            if let c = choisie {
                NotesColle(modele: modele, colle: c) { choisie = nil }
            } else {
                List {
                    Section {
                        HStack {
                            Button("Veille") { jour = ColleCpge.decaler(jour, -1) }
                            Spacer()
                            if jour != aujourdhui { Button("Aujourd'hui") { jour = aujourdhui } }
                            Spacer()
                            Button("Lendemain") { jour = ColleCpge.decaler(jour, 1) }
                        }
                        .buttonStyle(.bordered)
                    }
                    Section(ColleCpge.libelleJour(jour, aujourdhui: aujourdhui)) {
                        Chargeur(modele: modele, cle: "colles-du-jour-\(jour)", charger: {
                            direct(ColleCpge.ordonner(try await modele.client!.mesCollesDuJour(jour: jour == aujourdhui ? nil : jour)))
                        }) { liste, _ in
                            if liste.isEmpty { Text("Aucune colle ce jour.") }
                            ForEach(liste) { c in
                                Button { choisie = c } label: { Ligne(titre: ColleCpge.titre(c), detail: ColleCpge.detail(c)) }
                            }
                        }
                    }
                    Section { Text("Le report d'une colle se fait sur le web.").font(Academie.police(.footnote)).foregroundStyle(.secondary) }
                }
                .navigationTitle("Mes colles")
            }
        }
        .masqueSiCapture()
    }
}

private struct NotesColle: View {
    let modele: AppModele
    let colle: ColleDuJour
    let retour: () -> Void
    @State private var rechargement = 0
    @State private var erreur: String?
    @State private var enCours = false
    @State private var resultat: String?

    private func agir(_ message: String, _ travail: @escaping () async throws -> Void) {
        enCours = true
        erreur = nil
        Task { @MainActor in
            defer { enCours = false }
            do {
                try await travail()
                resultat = message
                rechargement += 1
            } catch ErreurApi.nonAuthentifie {
                modele.sessionPerdue()
            } catch ErreurApi.appliTropAncienne(let m) {
                modele.miseAJourRequise = m
            } catch ErreurApi.horsLigne {
                erreur = "Pas de réseau : la note n'est pas enregistrée. Réessaie quand la connexion revient."
            } catch {
                erreur = error.localizedDescription
            }
        }
    }

    var body: some View {
        List {
            Section {
                Button("Retour à mes colles") { retour() }
                Text(ColleCpge.titre(colle)).font(Academie.police(.headline))
                if let r = resultat { Text(r).font(Academie.police(.footnote)) }
            }
            if let e = erreur { Section { MessageErreur(texte: e) } }
            Section("Élèves") {
                Chargeur(modele: modele, cle: "colle-\(colle.id)#\(rechargement)", charger: {
                    let membres = try await modele.client!.membresColle(colle.id)
                    let notes = try await modele.client!.notesColle(colle.id)
                    return direct((membres, notes))
                }) { donnees, _ in
                    if donnees.0.isEmpty { Text("Aucun élève dans ce trinôme.") }
                    ForEach(donnees.0) { m in
                        LigneNoteColle(membre: m, actuelle: ColleCpge.libelleNote(ColleCpge.noteCourante(m.eleveId, donnees.1)), enCours: enCours) { texte, absent, appreciation in
                            let corps = ColleCpge.corps(eleveId: m.eleveId, texte: texte, absent: absent, appreciation: appreciation)
                            agir("Note de \(m.libelle) enregistrée.") { _ = try await modele.client!.noterColle(colle.id, corps) }
                        }
                    }
                }
            }
        }
        .navigationTitle("Mes colles")
    }
}

private struct LigneNoteColle: View {
    let membre: MembreColle
    let actuelle: String
    let enCours: Bool
    let envoyer: (String, Bool, String) -> Void
    @State private var texte = ""
    @State private var absent = false
    @State private var appreciation = ""

    var body: some View {
        let e = ColleCpge.erreurSaisie(texte, absent: absent, appreciation: appreciation)
        VStack(alignment: .leading, spacing: 6) {
            Ligne(titre: membre.libelle, detail: actuelle)
            Toggle("Absent", isOn: $absent)
            if !absent { TextField("Note sur 20", text: $texte).keyboardType(.decimalPad) }
            TextField("Appréciation (facultatif)", text: $appreciation, axis: .vertical)
            if let e, !(texte.isEmpty && appreciation.isEmpty && !absent) { Text(e).font(Academie.police(.footnote)).foregroundStyle(.red) }
            Button("Enregistrer") {
                envoyer(texte, absent, appreciation)
                texte = ""; appreciation = ""; absent = false
            }
            .buttonStyle(.bordered)
            .disabled(enCours || e != nil)
        }
    }
}
#endif
