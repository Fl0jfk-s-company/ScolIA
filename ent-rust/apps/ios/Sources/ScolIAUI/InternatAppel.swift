#if os(iOS)
import ScolIACore
import SwiftUI

let ecranInternatAppel = EcranDeclare(.internatAppel) { EcranInternatAppel(modele: $0.modele, peutValider: $0.espace.valideInternat) }

// « Internat : appel de nuit » (socle 41, I10), miroir d'`InternatAppel.kt` : liste figée, un geste par élève, clôture et
// validation. Sans réseau, les gestes sont gardés chiffrés avec leur heure. Le serveur juge tout.

struct EcranInternatAppel: View {
    let modele: AppModele
    let peutValider: Bool
    @State private var choisi: String?
    @State private var version = 0
    @State private var type = "soir"
    @State private var message: String?
    @State private var erreur: String?
    @State private var envoi = false
    private let nuit = InternatAppel.nuitEnCours(Date())

    var body: some View {
        List {
            let attente = attenteActuelle()
            if attente > 0 {
                Section {
                    Text("\(attente) pointage(s) enregistré(s) sur le téléphone, non envoyé(s).")
                    Button("Envoyer maintenant") { Task { await envoyer() } }.disabled(envoi)
                }
            }
            if let e = erreur { MessageErreur(texte: e) }
            if let m = message { Text(m) }
            if let id = choisi {
                Button("Retour aux appels") { choisi = nil; message = nil; version += 1 }
                Chargeur(modele: modele, cle: "internat-appel-\(id)-\(version)", charger: { () async throws -> Lecture<VueAppelNuit> in
                    if let l = modele.lecteur {
                        return try await l.lire(InternatAppel.cheminVue(id), VueAppelNuit.self)
                    }
                    return Lecture(valeur: try await modele.client!.vueAppelNuit(id), horsLigne: false, horodatage: Date())
                }) { brute, _ in
                    AppelDeNuit(modele: modele, peutValider: peutValider, v: InternatAppel.appliquer(brute, modele.journalNuit.enAttente()), pointer: pointer,
                                apres: { m in message = m; version += 1 })
                }
            } else {
                Section("Nuit du \(Internat.date(nuit))") {
                    Chargeur(modele: modele, cle: "internat-appels-\(nuit)-\(version)", charger: { () async throws -> Lecture<[AppelNuit]> in
                        if let l = modele.lecteur {
                            return try await l.lire(InternatAppel.cheminNuit(nuit), [AppelNuit].self)
                        }
                        return Lecture(valeur: try await modele.client!.appelsNuit(nuit), horsLigne: false, horodatage: Date())
                    }) { appels, _ in
                        if appels.isEmpty { Text(InternatAppel.aucunAppel) }
                        ForEach(appels) { a in
                            Button { choisi = a.id; message = nil } label: {
                                Ligne(titre: InternatAppel.libelleType(a.typeAppel), detail: "\(a.nbAttendus ?? 0) attendus",
                                      droite: InternatAppel.libelleEtat(a.etat))
                            }
                        }
                    }
                }
                Section("Commencer un appel") {
                    Picker("Type", selection: $type) {
                        ForEach(InternatAppel.types, id: \.code) { Text($0.libelle).tag($0.code) }
                    }
                    Button("Ouvrir l'appel") { Task { await ouvrir() } }.disabled(envoi)
                }
            }
            Section { Text(InternatAppel.mentionWeb).font(.footnote).foregroundStyle(.secondary) }
        }
        .navigationTitle("Appel de nuit")
        .masqueSiCapture()
        .task { modele.relireJournalNuit(); version += 1 }
    }

    private func attenteActuelle() -> Int {
        _ = version
        return modele.journalNuit.enAttente().count
    }

    @MainActor
    private func ouvrir() async {
        await agir {
            let corps = OuvertureAppelNuit(nuit: nuit, typeAppel: type)
            let vue = try await modele.cles.executer("internat-ouvrir:\(nuit):\(type)") { (k: String) async throws -> VueAppelNuit in
                try await modele.client!.ouvrirAppelNuit(corps, cle: k)
            }
            choisi = vue.appel.id
            return nil
        }
    }

    @MainActor
    private func pointer(_ appel: String, _ eleve: String, _ marque: String) {
        modele.journalNuit.noter(PointageEnAttente(appel: appel, eleve: eleve, marque: marque, a: ISO8601DateFormatter().string(from: Date())))
        modele.enregistrerJournalNuit()
        Task { await envoyer() }
    }

    @MainActor
    private func envoyer() async {
        await agir {
            defer { modele.enregistrerJournalNuit() }
            let r = try await modele.client!.envoyerPointagesNuit(modele.journalNuit, cles: modele.cles)
            if r.refuses > 0 { return "Pointage refusé. \(r.motif ?? "")" }
            if r.restants > 0 { return "Sans réseau : pointage gardé sur le téléphone." }
            return "Pointage enregistré."
        }
    }

    @MainActor
    private func agir(_ action: () async throws -> String?) async {
        envoi = true
        erreur = nil
        message = nil
        defer { envoi = false; version += 1 }
        do {
            message = try await action()
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            modele.miseAJourRequise = m
        } catch {
            erreur = error.localizedDescription
        }
    }
}

private struct AppelDeNuit: View {
    let modele: AppModele
    let peutValider: Bool
    let v: VueAppelNuit
    let pointer: (String, String, String) -> Void
    let apres: (String) -> Void
    @State private var confirmer = false
    @State private var envoi = false

    private var clore: Bool { v.appel.etat == "ouvert" }

    var body: some View {
        Text("\(InternatAppel.libelleType(v.appel.typeAppel)) · \(InternatAppel.libelleEtat(v.appel.etat))").font(.headline)
        Text(InternatAppel.resume(v))
        ForEach(InternatAppel.ordonner(v.lignes)) { l in
            VStack(alignment: .leading) {
                Ligne(titre: InternatAppel.nom(l), detail: InternatAppel.lieu(l) + (l.permission.map { " · Permission : \($0)" } ?? ""), droite: InternatAppel.libelleMarque(l.marque))
                if l.conflit == true { Text("Deux pointages contradictoires : à vérifier.").foregroundStyle(.red) }
                if l.renvoiInfirmerie == true { Text("Voir l'infirmerie.") }
                if clore {
                    Menu(l.marque == nil ? "Pointer" : "Changer") {
                        ForEach(InternatAppel.marquesPossibles(l.statut), id: \.code) { m in
                            Button(m.libelle) { pointer(v.appel.id, l.eleveId, m.code) }
                        }
                    }
                }
            }
        }
        if clore || (v.appel.etat == "clos" && peutValider) {
            Button(clore ? "Clore l'appel" : "Valider l'appel") { confirmer = true }
                .disabled(envoi || !modele.journalNuit.pour(v.appel.id).isEmpty)
                .confirmationDialog(clore ? "Clore l'appel ?" : "Valider l'appel ?", isPresented: $confirmer, titleVisibility: .visible) {
                    Button("Confirmer") { Task { await terminer() } }
                } message: {
                    Text("Les élèves non pointés ou absents ouvrent un cas selon la procédure.")
                }
        }
    }

    @MainActor
    private func terminer() async {
        envoi = true
        defer { envoi = false }
        let id = v.appel.id
        do {
            if clore {
                let r = try await modele.cles.executer("internat-cloture:\(id)") { (k: String) async throws -> ClotureAppelNuit in
                    try await modele.client!.cloturerAppelNuit(id, cle: k)
                }
                apres(InternatAppel.messageCloture(r.casOuverts?.count ?? 0))
            } else {
                let r = try await modele.cles.executer("internat-validation:\(id)") { (k: String) async throws -> ValidationAppelNuit in
                    try await modele.client!.validerAppelNuit(id, cle: k)
                }
                apres(InternatAppel.messageValidation(r))
            }
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            modele.miseAJourRequise = m
        } catch {
            apres(error.localizedDescription)
        }
    }
}
#endif
