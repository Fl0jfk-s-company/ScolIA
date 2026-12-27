#if os(iOS)
import ScolIACore
import SwiftUI

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

let ecranRetenuesAed = EcranDeclare(.retenuesAed) { EcranRetenuesAed(modele: $0.modele) }

private func jourIso(_ d: Date) -> String {
    let c = Calendar(identifier: .gregorian).dateComponents([.year, .month, .day], from: d)
    return String(format: "%04d-%02d-%02d", c.year ?? 0, c.month ?? 0, c.day ?? 0)
}

/// Discipline (socle 13, D11), miroir de `RetenuesAed.kt` : séances de retenue de la semaine, puis l'appel d'une séance
/// (présent, en retard, absent, excusé ; travail rendu), enregistré après confirmation, et clôture. Ni motif ni donneur.
/// Le serveur juge qui voit quelle séance. Lecture directe, aucune copie hors ligne.
struct EcranRetenuesAed: View {
    let modele: AppModele
    @State private var ouverte: SeanceRetenue?

    var body: some View {
        Group {
            if let s = ouverte {
                AppelRetenue(modele: modele, seance: s) { ouverte = nil }
            } else {
                List {
                    Section { Text("Les \(RetenuesAed.jours) prochains jours. Ouvrez une séance pour faire l'appel.").font(Academie.police(.subheadline)) }
                    ForEach(modele.journalRetenue.seancesEnAttente(), id: \.self) { id in
                        PointagesEnAttente(modele: modele, seanceId: id) {}
                    }
                    Chargeur(modele: modele, cle: "retenues-seances", charger: {
                        let du = Date()
                        let au = Calendar.current.date(byAdding: .day, value: RetenuesAed.jours - 1, to: du) ?? du
                        return direct(RetenuesAed.ordonner(try await modele.client!.seancesRetenue(du: jourIso(du), au: jourIso(au))))
                    }) { l, recharger in
                        if l.isEmpty { Text("Aucune séance de retenue sur la période.") }
                        ForEach(l) { s in
                            Button { ouverte = s } label: { Ligne(titre: RetenuesAed.titre(s), detail: RetenuesAed.detailSeance(s)) }
                        }
                        Button("Actualiser") { recharger() }
                    }
                }
                .navigationTitle("Retenues")
            }
        }
        .masqueSiCapture()
    }
}

/// Pointages gardés sur le téléphone pour une séance, avec leur envoi.
private struct PointagesEnAttente: View {
    let modele: AppModele
    let seanceId: String
    let envoye: () -> Void
    @State private var envoi = false
    @State private var message: String?

    var body: some View {
        let n = modele.journalRetenue.enAttente(seanceId).count
        if n > 0 || message != nil {
            Section {
                if let m = message { Text(m).font(Academie.police(.footnote)) }
                if n > 0 {
                    Text(JournalRetenue.libelleEnAttente(n)).foregroundStyle(.red)
                    Button("Envoyer maintenant") { Task { await envoyer() } }.disabled(envoi)
                }
            }
        }
    }

    @MainActor
    private func envoyer() async {
        envoi = true
        defer { envoi = false }
        do {
            let traites = modele.journalRetenue.enAttente(seanceId)
            let liste = try await modele.client!.listeRetenue(seanceId)
            let corps = modele.journalRetenue.aEnvoyer(liste)
            if let b = corps {
                try await modele.cles.executer(RetenuesAed.intentionPointer(seanceId, b), famille: "retenue-\(seanceId)") { (k: String) in
                    try await modele.client!.pointerRetenue(seanceId, b, cle: k)
                }
            }
            message = JournalRetenue.libelleBilan(modele.journalRetenue.solder(liste, traites: traites, envoye: corps))
            modele.enregistrerJournalRetenue()
            envoye()
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            modele.miseAJourRequise = m
        } catch {
            message = error.localizedDescription
        }
    }
}

private struct AppelRetenue: View {
    let modele: AppModele
    let seance: SeanceRetenue
    let retour: () -> Void
    @State private var version = 0
    // Choix en mémoire seulement.
    @State private var choix: [String: String] = [:]
    @State private var travail: [String: Bool] = [:]
    @State private var confirmerPointer = false
    @State private var confirmerClore = false
    @State private var envoi = false
    @State private var erreur: String?
    @State private var info: String?

    var body: some View {
        List {
            Section { Button("‹ Les séances") { retour() } }
            if let i = info { Section { Text(i).accessibilityAddTraits(.updatesFrequently) } }
            if let e = erreur { Section { MessageErreur(texte: e) } }
            PointagesEnAttente(modele: modele, seanceId: seance.id) { version += 1 }
            Section { Text(RetenuesAed.infoAbsence).font(Academie.police(.footnote)) }
            Chargeur(modele: modele, cle: "retenue-liste-\(seance.id)#\(version)", charger: { direct(try await modele.client!.listeRetenue(seance.id)) }) { l, _ in
                let pointable = RetenuesAed.pointable(l.seance)
                if l.lignes.isEmpty { Text("Aucun élève affecté à cette séance.") }
                ForEach(l.lignes) { ligne in
                    let actuel = choix[ligne.punitionId] ?? ligne.presence
                    VStack(alignment: .leading, spacing: 6) {
                        Ligne(
                            titre: ligne.eleveNom + (ligne.classe.map { " (\($0))" } ?? ""),
                            detail: [ligne.travail.flatMap { $0.isEmpty ? nil : "Travail : \($0)" }, ligne.dureeMinutes.map { "\($0) min" }, ligne.presence.map { "Pointé : \(RetenuesAed.libellePresence($0))" }]
                                .compactMap { $0 }.joined(separator: " · ")
                        )
                        if pointable && RetenuesAed.choisissable(ligne) {
                            Picker("Présence", selection: Binding(get: { actuel ?? "" }, set: { choix[ligne.punitionId] = $0 })) {
                                ForEach(RetenuesAed.presences, id: \.self) { Text(RetenuesAed.libellePresence($0)).tag($0) }
                            }
                            .pickerStyle(.segmented)
                            if actuel == "present" || actuel == "retard" {
                                Toggle("Travail rendu", isOn: Binding(get: { travail[ligne.punitionId] ?? ligne.travailRendu ?? false }, set: { travail[ligne.punitionId] = $0 }))
                            }
                        }
                    }
                }
                if pointable {
                    let restants = RetenuesAed.restants(l, choix: choix).count
                    if restants > 0 { Text("\(restants) élève(s) sans pointage.").font(Academie.police(.footnote)) }
                    Button("Enregistrer l'appel") { erreur = nil; confirmerPointer = true }
                        .disabled(envoi || RetenuesAed.corps(choix: choix, travail: travail) == nil)
                    if !RetenuesAed.peutClore(l) { Text(RetenuesAed.infoClore).font(Academie.police(.footnote)) }
                    Button("Clore la séance") { erreur = nil; confirmerClore = true }.disabled(envoi || !RetenuesAed.peutClore(l))
                } else {
                    Text("Séance \(RetenuesAed.libelleEtat(l.seance.etat).lowercased()) : l'appel n'est plus modifiable ici.")
                }
            }
        }
        .navigationTitle(RetenuesAed.titre(seance))
        .navigationBarTitleDisplayMode(.inline)
        .confirmationDialog(RetenuesAed.questionPointer(RetenuesAed.corps(choix: choix, travail: travail)?.lignes.count ?? 0), isPresented: $confirmerPointer, titleVisibility: .visible) {
            Button("Enregistrer") { Task { await pointer() } }
            Button("Annuler", role: .cancel) {}
        }
        .confirmationDialog(RetenuesAed.questionClore, isPresented: $confirmerClore, titleVisibility: .visible) {
            Button("Clore") { Task { await clore() } }
            Button("Annuler", role: .cancel) {}
        }
    }

    @MainActor
    private func pointer() async {
        guard let corps = RetenuesAed.corps(choix: choix, travail: travail) else { return }
        // Des pointages attendent déjà : les nouveaux les rejoignent et tout part après relecture.
        if !modele.journalRetenue.enAttente(seance.id).isEmpty { garder(corps); return }
        envoi = true
        erreur = nil
        defer { envoi = false }
        do {
            try await modele.cles.executer(RetenuesAed.intentionPointer(seance.id, corps), famille: "retenue-\(seance.id)") { (k: String) in
                try await modele.client!.pointerRetenue(seance.id, corps, cle: k)
            }
            info = "Appel enregistré."
            choix = [:]; travail = [:]
            version += 1
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            modele.miseAJourRequise = m
        } catch ErreurApi.horsLigne {
            garder(corps)
        } catch {
            erreur = error.localizedDescription
            version += 1
        }
    }

    @MainActor
    private func garder(_ corps: PointerRetenueBody) {
        modele.journalRetenue.noter(seance.id, corps)
        modele.enregistrerJournalRetenue()
        choix = [:]; travail = [:]
        info = JournalRetenue.garde
        version += 1
    }

    @MainActor
    private func clore() async {
        await executer(RetenuesAed.intentionClore(seance.id), "Séance close.") { k in try await modele.client!.clorePointageRetenue(seance.id, cle: k) }
    }

    @MainActor
    private func executer(_ intention: String, _ ok: String, _ appel: @escaping (String) async throws -> Void) async {
        envoi = true
        erreur = nil
        defer { envoi = false }
        do {
            try await modele.cles.executer(intention, famille: "retenue-\(seance.id)") { (k: String) in try await appel(k) }
            info = ok
            version += 1
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            modele.miseAJourRequise = m
        } catch ErreurApi.horsLigne {
            erreur = RetenuesAed.messageCoupure
            version += 1
        } catch {
            // Refus du serveur (séance déjà tenue, élève hors séance…) : message tel quel, état relu.
            erreur = error.localizedDescription
            version += 1
        }
    }
}
#endif
