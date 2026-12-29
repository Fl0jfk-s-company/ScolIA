#if os(iOS)
import Foundation
import ScolIACore
import SwiftUI

// « Nouvelle demande » : le professeur part d'un de ses cours d'un jour donné, miroir de `DepotDemandeEdt.kt` (Android).

private func jourIso(_ d: Date) -> String {
    let c = Calendar(identifier: .gregorian).dateComponents([.year, .month, .day], from: d)
    return String(format: "%04d-%02d-%02d", c.year ?? 0, c.month ?? 0, c.day ?? 0)
}

private func heureIso(_ d: Date) -> String {
    let c = Calendar(identifier: .gregorian).dateComponents([.hour, .minute], from: d)
    return String(format: "%02d:%02d:00", c.hour ?? 0, c.minute ?? 0)
}

struct DepotDemandeEdt: View {
    let modele: AppModele
    let moi: String
    let deposee: (String) -> Void
    @Environment(\.dismiss) private var fermer
    @State private var jour = Date()
    @State private var seance: SeanceEdtJour?
    @State private var nature = ""
    @State private var nouveauJour = Date()
    @State private var debut = Date()
    @State private var fin = Date().addingTimeInterval(3600)
    @State private var salle: String?
    @State private var jourCollegue = Date()
    @State private var collegue: String?
    @State private var raison = ""
    @State private var erreur: String?
    @State private var envoi = false

    var body: some View {
        List {
            Section("Cours concerné") {
                DatePicker("Jour du cours", selection: $jour, displayedComponents: .date)
                    .onChange(of: jour) { _, _ in seance = nil; collegue = nil }
                Chargeur(modele: modele, cle: "edt-mes-cours:\(jourIso(jour))", charger: {
                    let l = try await modele.client!.seancesEdtDuJour(jourIso(jour), profUserId: moi)
                    return Lecture(valeur: l, horsLigne: false, horodatage: Date())
                }) { l, _ in
                    if l.isEmpty { Text(DemandesEdt.pasDeCours) }
                    ForEach(l) { s in
                        choix(DemandesEdt.ligneSeance(s), seance?.id == s.id) { seance = s; collegue = nil }
                    }
                }
            }
            Section("Ce que vous demandez") {
                ForEach(DemandesEdt.naturesDepot, id: \.self) { n in
                    choix(DemandesEdt.libelleNature(n), nature == n) { nature = n }
                }
            }
            if nature == "deplacement" || nature == "rattrapage" {
                Section("Nouveau créneau") {
                    DatePicker("Nouveau jour", selection: $nouveauJour, displayedComponents: .date)
                    DatePicker("Début", selection: $debut, displayedComponents: .hourAndMinute)
                    DatePicker("Fin", selection: $fin, displayedComponents: .hourAndMinute)
                }
            }
            if nature == "salle" {
                Section("Salle souhaitée") {
                    Chargeur(modele: modele, cle: "edt-salles", charger: {
                        let l = try await modele.client!.sallesEdt()
                        return Lecture(valeur: l, horsLigne: false, horodatage: Date())
                    }) { l, _ in
                        ForEach(l) { s in choix(s.libelle, salle == s.id) { salle = s.id } }
                    }
                }
            }
            if nature == "echange" {
                Section("Cours du collègue (même classe)") {
                    DatePicker("Jour", selection: $jourCollegue, displayedComponents: .date)
                        .onChange(of: jourCollegue) { _, _ in collegue = nil }
                    if let classe = seance?.classeId {
                        Chargeur(modele: modele, cle: "edt-collegue:\(classe):\(jourIso(jourCollegue))", charger: {
                            let l = try await modele.client!.seancesEdtDuJour(jourIso(jourCollegue), classeId: classe)
                            return Lecture(valeur: l.filter { $0.profUserId != moi }, horsLigne: false, horodatage: Date())
                        }) { l, _ in
                            if l.isEmpty { Text(DemandesEdt.pasDeCoursCollegue) }
                            ForEach(l) { s in choix(DemandesEdt.ligneSeance(s), collegue == s.id) { collegue = s.id } }
                        }
                    } else {
                        Text(DemandesEdt.pasDeCoursCollegue)
                    }
                }
            }
            Section {
                TextField("Pourquoi (facultatif)", text: $raison, axis: .vertical).lineLimit(1...4)
                if let e = erreur { MessageErreur(texte: e) }
                Button("Envoyer la demande") { Task { await envoyer() } }
                    .disabled(envoi)
                    .accessibilityIdentifier("edt-envoyer")
            }
        }
        .navigationTitle("Nouvelle demande")
        .masqueSiCapture()
    }

    private func choix(_ libelle: String, _ choisi: Bool, _ action: @escaping () -> Void) -> some View {
        Button(action: action) {
            HStack {
                Text(libelle).foregroundStyle(.primary)
                Spacer()
                if choisi { Image(systemName: "checkmark").accessibilityHidden(true) }
            }
        }
        .accessibilityAddTraits(choisi ? .isSelected : [])
    }

    @MainActor
    private func envoyer() async {
        let (corps, manque) = DemandesEdt.formerDepot(
            nature: nature, seanceId: seance?.id, nouveauJour: jourIso(nouveauJour), debut: heureIso(debut), fin: heureIso(fin),
            lieuId: salle, collegueSeanceId: collegue, raison: raison
        )
        guard let c = corps else { erreur = manque; return }
        envoi = true
        erreur = nil
        defer { envoi = false }
        do {
            let r = try await modele.cles.executer(DemandesEdt.intentionDepot(c), famille: DemandesEdt.familleIntention) { (k: String) async throws -> ResultatDemandeEdt in
                try await modele.client!.deposerDemandeEdt(c, cle: k)
            }
            deposee(DemandesEdt.libelleDepot(r))
            fermer()
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            modele.miseAJourRequise = m
        } catch ErreurApi.interdit {
            erreur = DemandesEdt.refus
        } catch {
            erreur = error.localizedDescription
        }
    }
}
#endif
