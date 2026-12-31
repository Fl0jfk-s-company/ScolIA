#if os(iOS)
import ScolIACore
import SwiftUI

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

/// Déclaration de l'écran du module « Familles à relancer » (une ligne dans `RegistreEcrans`).
let ecranRelancesFamilles = EcranDeclare(.relancesFamilles) { EcranRelancesFamilles(modele: $0.modele) }

/// Familles à relancer (socle 12, AS5), miroir de `RelancesFamilles.kt` : les absences sans réponse et la trace d'un contact avec
/// la famille (canal, issue, note interne jamais visible de la famille). Le serveur juge le droit `assiduite.suivre`. Courriers sur le web.
struct EcranRelancesFamilles: View {
    let modele: AppModele
    @State private var rechargement = 0
    @State private var erreur: String?
    @State private var resultat: String?
    @State private var enCours = false
    @State private var ouverte: String?
    @State private var canal = "telephone"
    @State private var issue = "joint"
    @State private var note = ""

    private func envoyer(_ l: LigneSansReponse) {
        if let e = RelancesFamilles.erreurNote(note) { erreur = e; return }
        let corps = RelancesFamilles.corps(l.episode, canal: canal, issue: issue, note: note)
        enCours = true
        erreur = nil
        Task { @MainActor in
            defer { enCours = false }
            do {
                _ = try await modele.client!.tracerContact(corps)
                resultat = "Contact tracé pour \(l.nom)."
                ouverte = nil
                note = ""
                rechargement += 1
            } catch ErreurApi.nonAuthentifie {
                modele.sessionPerdue()
            } catch ErreurApi.appliTropAncienne(let m) {
                modele.miseAJourRequise = m
            } catch ErreurApi.horsLigne {
                erreur = "Pas de réseau : le contact n'est pas enregistré. Réessaie quand la connexion revient."
            } catch {
                erreur = error.localizedDescription
            }
        }
    }

    var body: some View {
        List {
            if let r = resultat { Section { Text(r).font(Academie.police(.footnote)) } }
            if let e = erreur { Section { MessageErreur(texte: e) } }
            Chargeur(modele: modele, cle: "sans-reponse#\(rechargement)", charger: {
                direct(RelancesFamilles.ordonner(try await modele.client!.lignesSansReponse()))
            }) { lignes, _ in
                SectionQualification(modele: modele)
                Section("Absences sans réponse") {
                    if lignes.isEmpty { Text("Aucune absence sans réponse.") }
                    ForEach(lignes) { l in
                        VStack(alignment: .leading, spacing: 6) {
                            Ligne(titre: l.nom, detail: RelancesFamilles.detail(l.episode))
                            if ouverte != l.id {
                                Button("Tracer un contact") { ouverte = l.id; erreur = nil }.buttonStyle(.bordered)
                            } else {
                                Picker("Canal", selection: $canal) { ForEach(RelancesFamilles.canaux) { Text($0.libelle).tag($0.code) } }
                                Picker("Issue", selection: $issue) { ForEach(RelancesFamilles.issues) { Text($0.libelle).tag($0.code) } }
                                TextField("Note interne (jamais vue de la famille)", text: $note, axis: .vertical)
                                HStack {
                                    Button("Enregistrer le contact") { envoyer(l) }.buttonStyle(.borderedProminent).disabled(enCours)
                                    Button("Annuler") { ouverte = nil }.buttonStyle(.bordered)
                                }
                            }
                        }
                    }
                }
                Section { Text("Les courriers aux familles se préparent sur le web.").font(Academie.police(.footnote)).foregroundStyle(.secondary) }
            }
        }
        .navigationTitle("Familles à relancer")
        .masqueSiCapture()
    }
}
#endif
