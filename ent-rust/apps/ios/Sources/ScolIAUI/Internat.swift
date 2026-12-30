#if os(iOS)
import ScolIACore
import SwiftUI

/// Internat de mon enfant (socle 41), miroir de `Internat.kt` : annoncer une absence en deux gestes (départ et nombre de
/// nuits, puis confirmation) et suivre les demandes. Le serveur juge. Rien en cache hors ligne.
struct EcranInternatFamille: View {
    let modele: AppModele

    var body: some View {
        AvecEnfants(modele: modele) { enfant in
            InternatEnfant(modele: modele, enfant: enfant)
        }
        .navigationTitle("Internat de mon enfant")
        .masqueSiCapture()
    }
}

private struct InternatEnfant: View {
    let modele: AppModele
    let enfant: EnfantFamille
    @State private var decalage = 0
    @State private var nuits = 1
    @State private var confirmer = false
    @State private var envoi = false
    @State private var erreur: String?
    @State private var version = 0

    var body: some View {
        List {
            Chargeur(modele: modele, cle: "internat-planning-\(enfant.id)", charger: {
                var temps: [TempsInternat] = []
                do { temps = try await modele.client!.planningInternat(enfant.id).etudesEtActivites } catch ErreurApi.interdit {}
                return Lecture(valeur: temps, horsLigne: false, horodatage: Date())
            }) { (temps: [TempsInternat], _) in
                if !temps.isEmpty {
                    Section("Études et activités à venir") {
                        ForEach(temps.indices, id: \.self) { i in
                            let t = temps[i]
                            Ligne(titre: t.libelle, detail: [libelleTempsInternat(t.debut), t.lieu].compactMap { $0 }.joined(separator: " · "))
                        }
                    }
                }
            }
            Section("Annoncer une absence") {
                Picker("Départ", selection: $decalage) {
                    ForEach(Internat.departs, id: \.decalage) { Text($0.libelle).tag($0.decalage) }
                }
                Picker("Durée", selection: $nuits) {
                    ForEach(Internat.durees, id: \.nuits) { Text($0.libelle).tag($0.nuits) }
                }
                if let e = erreur { MessageErreur(texte: e) }
                Button("Annoncer l'absence") { confirmer = true }
                    .disabled(envoi)
            }
            Chargeur(modele: modele, cle: "internat-absences-\(enfant.id)-\(version)", charger: {
                Lecture(valeur: Internat.ordonner(try await modele.client!.absencesInternat(enfant.id)), horsLigne: false, horodatage: Date())
            }) { absences, _ in
                Section("Absences de \(enfant.prenom)") {
                    if absences.isEmpty { Text("Aucune absence d'internat annoncée.") }
                    ForEach(absences) { a in
                        VStack(alignment: .leading) {
                            Ligne(titre: Internat.periode(a.duNuit, a.auNuit), detail: Internat.libelleStatutAbsence(a.statut))
                            ForEach(Internat.complements(a), id: \.self) { Text($0).font(Academie.police(.footnote)).foregroundStyle(.secondary) }
                        }
                    }
                }
            }
            Section { Text(Internat.mentionWeb).font(Academie.police(.footnote)).foregroundStyle(.secondary) }
        }
        .confirmationDialog("Annoncer cette absence ?", isPresented: $confirmer, titleVisibility: .visible) {
            Button("Annoncer") { Task { await envoyer() } }
        } message: {
            let p = Internat.plageNuits(aujourdhui: Date(), decalage: decalage, nuits: nuits)
            Text("\(enfant.prenom) : \(Internat.periode(p.du, p.au)). Le serveur vérifie l'heure limite et vos droits.")
        }
    }

    @MainActor
    private func envoyer() async {
        envoi = true
        erreur = nil
        defer { envoi = false }
        let p = Internat.plageNuits(aujourdhui: Date(), decalage: decalage, nuits: nuits)
        let c = AnnonceAbsenceInternat(eleveId: enfant.id, duNuit: p.du, auNuit: p.au)
        do {
            _ = try await modele.cles.executer(Internat.intention(c)) { (k: String) async throws -> AbsenceInternat in
                try await modele.client!.annoncerAbsenceInternat(c, cle: k)
            }
            version += 1
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            modele.miseAJourRequise = m
        } catch {
            erreur = error.localizedDescription
        }
    }
}

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

/// La nuit à l'internat, pour le surveillant : qui est attendu, dans quelle chambre. Lecture seule ; l'appel de la nuit se
/// fait dans l'écran d'appel. Un élève protégé n'est jamais nommé. Rien en cache hors ligne.
struct EcranInternatNuit: View {
    let modele: AppModele
    @State private var versionAlertes = 0
    @State private var erreurAlerte: String?

    var body: some View {
        let nuit = Internat.jourIso(Date())
        List {
            // INT-251 : alertes d'astreinte à accuser ; sans droit ou sans réseau, rien ne s'affiche.
            if let e = erreurAlerte { MessageErreur(texte: e) }
            Chargeur(modele: modele, cle: "internat-astreinte-\(versionAlertes)", charger: {
                direct(((try? await modele.client!.alertesNuit()) ?? []).filter(\.aAccuser))
            }) { alertes, _ in
                ForEach(alertes) { a in
                    Text("Alerte d'astreinte en attente de votre accusé.")
                    Button("J'accuse réception") {
                        Task {
                            do {
                                try await modele.client!.accuserAlerteNuit(a.sourceId)
                                versionAlertes += 1
                            } catch {
                                erreurAlerte = error.localizedDescription
                            }
                        }
                    }
                    .buttonStyle(.borderedProminent)
                }
            }
            Chargeur(modele: modele, cle: "internat-attendu-\(nuit)", charger: {
                Lecture(valeur: try await modele.client!.attenduNuit(nuit), horsLigne: false, horodatage: Date())
            }) { attendu, _ in
                Section { Text(Internat.resume(attendu.lignes)) }
                ForEach(Internat.ordonnerAttendu(attendu.lignes)) { l in
                    Ligne(titre: Internat.nomEleve(l), detail: Internat.emplacement(l), droite: Internat.libelleStatutAttendu(l.statut))
                }
            }
        }
        .navigationTitle("Internat : la nuit")
        .masqueSiCapture()
    }
}

/// Écrans des modules (registre).
let ecranInternatFamille = EcranDeclare(.internatFamille) { EcranInternatFamille(modele: $0.modele) }
let ecranInternatNuit = EcranDeclare(.internatNuit) { EcranInternatNuit(modele: $0.modele) }
#endif
