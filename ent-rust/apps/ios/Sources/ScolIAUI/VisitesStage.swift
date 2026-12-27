#if os(iOS)
import SwiftUI
import ScolIACore

/// Mes stagiaires (référent), miroir de `VisitesStage.kt` : les visites à faire de chacun et la saisie du compte rendu.
struct EcranVisitesStage: View {
    let modele: AppModele

    private struct Donnees {
        let stagiaires: [Stagiaire]
        let visites: [VisiteAFaire]
    }

    var body: some View {
        Chargeur(modele: modele, cle: "mes-stagiaires", charger: {
            let s = try await modele.client!.mesStagiaires()
            let v = try await modele.client!.visitesAFaire()
            return Lecture(valeur: Donnees(stagiaires: s, visites: v), horsLigne: false, horodatage: Date())
        }) { d, recharger in
            List {
                if d.stagiaires.isEmpty { Text("Aucun stagiaire à suivre.") }
                ForEach(d.stagiaires) { s in
                    Section {
                        Ligne(titre: s.eleve, detail: s.organisme)
                        ForEach(d.visites.filter { $0.stageId == s.stageId }) { v in
                            NavigationLink(VisitesStage.detail(v)) {
                                SaisieVisite(modele: modele, v: v, recharger: { recharger() })
                            }
                        }
                    }
                }
            }
        }
        .navigationTitle("Mes stagiaires")
    }
}

private struct SaisieVisite: View {
    let modele: AppModele
    let v: VisiteAFaire
    let recharger: () -> Void
    @Environment(\.dismiss) private var fermer
    @State private var texte = ""
    @State private var present: Bool?
    @State private var securite: Bool?
    @State private var erreur: String?
    @State private var enCours = false

    var body: some View {
        Form {
            Text(VisitesStage.detail(v))
            if v.visiteId == nil {
                Button("Prévoir aujourd'hui") { Task { await envoyer() } }.disabled(enCours)
            } else {
                TextField("Compte rendu", text: $texte, axis: .vertical)
                choix("Élève présent", $present)
                choix("Sécurité correcte", $securite)
                Button("Enregistrer") { Task { await envoyer() } }
                    .disabled(enCours || texte.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
            }
            if let e = erreur { MessageErreur(texte: e) }
        }
        .navigationTitle("Visite")
    }

    private func choix(_ titre: String, _ valeur: Binding<Bool?>) -> some View {
        Picker(titre, selection: valeur) {
            Text("Non constaté").tag(Bool?.none)
            Text("Oui").tag(Bool?.some(true))
            Text("Non").tag(Bool?.some(false))
        }
    }

    @MainActor
    private func envoyer() async {
        enCours = true
        erreur = nil
        do {
            if let id = v.visiteId {
                try await modele.client!.compteRenduVisite(v.stageId, visite: id, texte: texte, present: present, securite: securite)
            } else {
                let f = DateFormatter()
                f.locale = Locale(identifier: "en_US_POSIX")
                f.dateFormat = "yyyy-MM-dd"
                try await modele.client!.prevoirVisite(v.stageId, type: v.typeVisite, jour: f.string(from: Date()))
            }
            recharger()
            fermer()
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch {
            erreur = error.localizedDescription
        }
        enCours = false
    }
}

/// Écran du module (registre).
let ecranVisitesStage = EcranDeclare(.mesStagiaires) { EcranVisitesStage(modele: $0.modele) }
#endif
