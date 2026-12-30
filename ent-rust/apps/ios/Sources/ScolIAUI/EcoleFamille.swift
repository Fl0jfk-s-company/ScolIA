#if os(iOS)
import ScolIACore
import SwiftUI

/// Appel du premier degré vu par la famille (trente jours) et annonce d'une absence. Absent sans appel d'école.
struct SectionAppelEcoleFamille: View {
    let modele: AppModele
    let eleveId: String

    var body: some View {
        Chargeur(modele: modele, cle: "ecole-appel-famille:\(eleveId)", charger: {
            let f = DateFormatter()
            f.locale = Locale(identifier: "en_US_POSIX")
            f.timeZone = TimeZone(identifier: "Europe/Paris")
            f.dateFormat = "yyyy-MM-dd"
            let au = Date()
            let du = au.addingTimeInterval(-30 * 86_400)
            let l = try await modele.client!.appelsFamilleEcole(eleveId, du: f.string(from: du), au: f.string(from: au))
            return Lecture(valeur: l, horsLigne: false, horodatage: Date())
        }) { appels, _ in
            if !appels.isEmpty {
                Section("Appel à l'école") {
                    NavigationLink("Prévenir d'une absence") { AnnonceAbsenceFamille(modele: modele, eleveId: eleveId) }
                    ForEach(Array(appels.enumerated()), id: \.offset) { _, a in
                        Ligne(titre: EcoleFamille.libelle(a), detail: EcoleFamille.presence(a))
                    }
                }
            }
        }
    }
}

private struct AnnonceAbsenceFamille: View {
    let modele: AppModele
    let eleveId: String
    @State private var jour = AbsencesPersonnel.aujourdhui()
    @State private var moment = "journee"
    @State private var motif = ""
    @State private var envoi = false
    @State private var message: String?

    var body: some View {
        Form {
            TextField("Jour (AAAA-MM-JJ)", text: $jour)
            Picker("Moment", selection: $moment) {
                ForEach(EcoleFamille.moments, id: \.code) { Text($0.libelle).tag($0.code) }
            }
            Chargeur(modele: modele, cle: "ecole-absence-motifs", charger: {
                let l = AppelParent.motifsProposes(try await modele.client!.motifsAccueil())
                return Lecture(valeur: l, horsLigne: false, horodatage: Date())
            }) { motifs, _ in
                Picker("Motif", selection: $motif) {
                    Text("Choisir").tag("")
                    ForEach(motifs, id: \.code) { Text($0.libelle).tag($0.code) }
                }
            }
            if let m = message { Text(m) }
            Button("Envoyer") { Task { await envoyer() } }
                .disabled(envoi || EcoleFamille.corps(eleveId: eleveId, jour: jour, moment: moment, motif: motif) == nil)
        }
        .navigationTitle("Prévenir d'une absence")
        .masqueSiCapture()
    }

    @MainActor
    private func envoyer() async {
        guard let corps = EcoleFamille.corps(eleveId: eleveId, jour: jour, moment: moment, motif: motif) else { return }
        envoi = true
        defer { envoi = false }
        do {
            _ = try await modele.cles.executer(EcoleFamille.intention(corps)) { (k: String) in try await modele.client!.declarerAbsenceFamille(corps, cle: k) }
            message = "Absence annoncée : l'école en est prévenue."
            motif = ""
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            modele.miseAJourRequise = m
        } catch {
            message = error.localizedDescription
        }
    }
}
#endif
