#if os(iOS)
import ScolIACore
import SwiftUI

/// Vie scolaire de l'enfant (socle 20), miroir de `DisciplineFamille.kt`, en lecture seule : punitions et retenues,
/// procédures disciplinaires, suivis éducatifs. Contester une punition et déposer des observations de défense se font ici (après confirmation) ; signatures et ouverture des pièces sur le web.
struct EcranDisciplineFamille: View {
    let modele: AppModele
    @State private var recharges = 0
    @State private var info: String?

    var body: some View {
        AvecEnfants(modele: modele) { enfant in
            List {
                if !DisciplineFamille.peutLire(enfant) {
                    Text(DisciplineFamille.sansDroit)
                } else {
                    Section("Punitions et retenues") {
                        if let i = info { Text(i) }
                        Chargeur(modele: modele, cle: "punitions-\(enfant.id)#\(recharges)", charger: {
                            Lecture(valeur: DisciplineFamille.ordonnerPunitions(try await modele.client!.punitionsFamille(enfant.id)), horsLigne: false, horodatage: Date())
                        }) { l, _ in
                            if l.isEmpty { Text("Aucune punition pour \(enfant.prenom).") }
                            ForEach(l) { p in
                                VStack(alignment: .leading) {
                                    Ligne(titre: p.typeLibelle, detail: DisciplineFamille.detailPunition(p))
                                    ForEach(DisciplineFamille.complementsPunition(p), id: \.self) { Text($0).font(Academie.police(.footnote)).foregroundStyle(.secondary) }
                                    if p.contestationEnCours { Text(DisciplineFamille.contestationEnCours).font(Academie.police(.footnote)) }
                                    if p.contestable { BoutonContester(modele: modele, punition: p) { info = $0; recharges += 1 } }
                                }
                            }
                        }
                    }
                    Section("Faits signalés") {
                        Chargeur(modele: modele, cle: "faits-\(enfant.id)", charger: {
                            Lecture(valeur: FaitsFamille.ordonner(try await modele.client!.faitsFamille(enfant.id)), horsLigne: false, horodatage: Date())
                        }) { l, _ in
                            if l.isEmpty { Text("Aucun fait signalé pour \(enfant.prenom).") }
                            ForEach(l) { f in
                                VStack(alignment: .leading) {
                                    Ligne(titre: FaitsFamille.titre(f), detail: FaitsFamille.detail(f))
                                    ForEach(FaitsFamille.complements(f), id: \.self) { Text($0).font(Academie.police(.footnote)).foregroundStyle(.secondary) }
                                }
                            }
                            Text(FaitsFamille.mention).font(Academie.police(.footnote)).foregroundStyle(.secondary)
                        }
                    }
                    Section("Procédures disciplinaires") {
                        Chargeur(modele: modele, cle: "procedures-\(enfant.id)#\(recharges)", charger: {
                            Lecture(valeur: try await modele.client!.proceduresFamille(enfant.id), horsLigne: false, horodatage: Date())
                        }) { l, _ in
                            if l.isEmpty { Text("Aucune procédure pour \(enfant.prenom).") }
                            ForEach(l) { p in
                                CarteProcedure(modele: modele, procedure: p) { info = $0; recharges += 1 }
                            }
                        }
                    }
                    Section("Suivis éducatifs") {
                        Chargeur(modele: modele, cle: "suivis-\(enfant.id)", charger: {
                            Lecture(valeur: DisciplineFamille.ordonnerSuivis(try await modele.client!.suivisFamille(enfant.id)), horsLigne: false, horodatage: Date())
                        }) { l, _ in
                            if l.isEmpty { Text("Aucun suivi pour \(enfant.prenom).") }
                            ForEach(l) { s in
                                VStack(alignment: .leading) {
                                    Ligne(titre: DisciplineFamille.lisible(s.motif), detail: DisciplineFamille.detailSuivi(s))
                                    ForEach(Array(s.entrees.enumerated()), id: \.offset) { _, e in
                                        Text(DisciplineFamille.ligneEntree(e)).font(Academie.police(.footnote)).foregroundStyle(.secondary)
                                    }
                                }
                            }
                        }
                    }
                    Section { Text(DisciplineFamille.mentionWeb).font(Academie.police(.footnote)).foregroundStyle(.secondary) }
                }
            }
        }
        .navigationTitle("Vie scolaire de l'enfant")
        .masqueSiCapture()
    }
}

/// Contestation écrite d'une punition : saisie puis confirmation ; le serveur juge le délai et le droit.
private struct BoutonContester: View {
    let modele: AppModele
    let punition: PunitionFamille
    let envoyee: (String) -> Void
    @State private var ouvert = false
    @State private var texte = ""
    @State private var confirmer = false
    @State private var envoi = false
    @State private var erreur: String?

    var body: some View {
        Button("Contester") { erreur = nil; ouvert = true }
            .buttonStyle(.borderless)
            .sheet(isPresented: $ouvert) {
                NavigationStack {
                    Form {
                        Section("Vos raisons") {
                            TextField("Texte", text: $texte, axis: .vertical).lineLimit(4...10)
                            Text("\(texte.unicodeScalars.count)/\(DisciplineFamille.maxContestation)").font(Academie.police(.footnote))
                        }
                        if let e = erreur { Section { MessageErreur(texte: e) } }
                    }
                    .navigationTitle("Contester")
                    .navigationBarTitleDisplayMode(.inline)
                    .masqueSiCapture()
                    .toolbar {
                        ToolbarItem(placement: .cancellationAction) { Button("Annuler") { ouvert = false }.disabled(envoi) }
                        ToolbarItem(placement: .confirmationAction) {
                            Button("Envoyer") { confirmer = true }.disabled(envoi || DisciplineFamille.contestation(texte) == nil)
                        }
                    }
                    .confirmationDialog(DisciplineFamille.questionContester, isPresented: $confirmer, titleVisibility: .visible) {
                        Button("Envoyer") { Task { await envoyer() } }
                        Button("Annuler", role: .cancel) {}
                    }
                }
            }
    }

    @MainActor
    private func envoyer() async {
        guard let b = DisciplineFamille.contestation(texte) else { return }
        envoi = true
        erreur = nil
        defer { envoi = false }
        do {
            let c = try await modele.cles.executer(DisciplineFamille.intentionContester(punition.id, b), famille: "contester:\(punition.id):") { (k: String) in
                try await modele.client!.contesterPunition(punition.id, b, cle: k)
            }
            ouvert = false
            envoyee(DisciplineFamille.infoContestation(c))
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            modele.miseAJourRequise = m
        } catch ErreurApi.horsLigne {
            erreur = DisciplineFamille.messageCoupure
        } catch {
            erreur = error.localizedDescription
        }
    }
}

/// Une procédure : état, faits, délai, ce que l'appelant a déjà déposé et, si le serveur l'autorise, le dépôt d'observations.
private struct CarteProcedure: View {
    let modele: AppModele
    let procedure: ProcedureFamille
    let deposee: (String) -> Void

    var body: some View {
        VStack(alignment: .leading) {
            Ligne(titre: "Procédure disciplinaire", detail: DisciplineFamille.detailProcedure(procedure))
            ForEach(DisciplineFamille.complementsProcedure(procedure), id: \.self) { Text($0).font(Academie.police(.footnote)).foregroundStyle(.secondary) }
            if !procedure.mesObservations.isEmpty {
                Text("Ce que vous avez déposé").font(Academie.police(.footnote).bold())
                ForEach(procedure.mesObservations) { o in
                    Text(DisciplineFamille.ligneObservation(o)).font(Academie.police(.footnote)).foregroundStyle(.secondary)
                }
            }
            if procedure.peutDeposer { BoutonObservations(modele: modele, procedure: procedure, deposee: deposee) }
        }
    }
}

/// Observations de défense (ou demande de rendez-vous) : choix du geste, texte, rappel du délai, puis confirmation.
/// Le serveur juge le délai et le droit ; son refus s'affiche tel quel, jamais de contournement.
private struct BoutonObservations: View {
    let modele: AppModele
    let procedure: ProcedureFamille
    let deposee: (String) -> Void
    @State private var ouvert = false
    @State private var nature = DisciplineFamille.natureEcrite
    @State private var texte = ""
    @State private var confirmer = false
    @State private var envoi = false
    @State private var erreur: String?

    var body: some View {
        Button("Présenter mes observations") { erreur = nil; ouvert = true }
            .buttonStyle(.borderless)
            .sheet(isPresented: $ouvert) {
                NavigationStack {
                    Form {
                        if let d = DisciplineFamille.delaiDefense(procedure) { Section { Text(d) } }
                        Section("Ce que vous déposez") {
                            Picker("Geste", selection: $nature) {
                                ForEach(DisciplineFamille.naturesDepot, id: \.code) { Text($0.libelle).tag($0.code) }
                            }
                            .pickerStyle(.inline)
                            .labelsHidden()
                        }
                        Section("Votre message") {
                            TextField("Texte", text: $texte, axis: .vertical).lineLimit(4...12)
                            Text("\(texte.unicodeScalars.count)/\(DisciplineFamille.maxDepot(nature))").font(Academie.police(.footnote))
                        }
                        if let e = erreur { Section { MessageErreur(texte: e) } }
                    }
                    .navigationTitle("Mes observations")
                    .navigationBarTitleDisplayMode(.inline)
                    .masqueSiCapture()
                    .toolbar {
                        ToolbarItem(placement: .cancellationAction) { Button("Annuler") { ouvert = false }.disabled(envoi) }
                        ToolbarItem(placement: .confirmationAction) {
                            Button("Envoyer") { confirmer = true }.disabled(envoi || DisciplineFamille.depotObservations(nature, texte) == nil)
                        }
                    }
                    .confirmationDialog(DisciplineFamille.questionDeposer, isPresented: $confirmer, titleVisibility: .visible) {
                        Button("Envoyer") { Task { await envoyer() } }
                        Button("Annuler", role: .cancel) {}
                    }
                }
            }
    }

    @MainActor
    private func envoyer() async {
        guard let b = DisciplineFamille.depotObservations(nature, texte) else { return }
        envoi = true
        erreur = nil
        defer { envoi = false }
        do {
            let o = try await modele.cles.executer(DisciplineFamille.intentionDeposer(procedure.id, b), famille: "observations:\(procedure.id):") { (k: String) in
                try await modele.client!.deposerObservations(procedure.id, b, cle: k)
            }
            ouvert = false
            texte = ""
            deposee(DisciplineFamille.infoDepot(o))
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            modele.miseAJourRequise = m
        } catch ErreurApi.horsLigne {
            erreur = DisciplineFamille.messageCoupureDepot
        } catch {
            erreur = error.localizedDescription
        }
    }
}

/// Ma discipline (élève) : les procédures adressées à l'élève, seule donnée que le serveur lui sert ; il peut y déposer ses observations.
struct EcranMaDiscipline: View {
    let modele: AppModele
    let eleveId: String?
    @State private var recharges = 0
    @State private var info: String?

    var body: some View {
        List {
            Section { Text(MaDiscipline.perimetre).font(Academie.police(.subheadline)) }
            if let id = eleveId {
                if let i = info { Section { Text(i) } }
                Chargeur(modele: modele, cle: "mes-punitions-\(id)", charger: {
                    var l: [PunitionFamille]?
                    if let brutes = try await modele.client!.mesPunitions(id) { l = DisciplineFamille.ordonnerPunitions(brutes) }
                    return Lecture(valeur: l, horsLigne: false, horodatage: Date())
                }) { (l: [PunitionFamille]?, _) in
                    // Réglage de l'établissement éteint : le serveur refuse, la section n'apparaît pas.
                    if let l {
                        Section("Mes punitions et retenues") {
                            if l.isEmpty { Text(MaDiscipline.punitionsVide) }
                            ForEach(l) { p in
                                VStack(alignment: .leading) {
                                    Ligne(titre: p.typeLibelle, detail: DisciplineFamille.detailPunition(p))
                                    ForEach(DisciplineFamille.complementsPunition(p), id: \.self) { Text($0).font(Academie.police(.footnote)).foregroundStyle(.secondary) }
                                }
                            }
                        }
                    }
                }
                Chargeur(modele: modele, cle: "mes-procedures-\(id)#\(recharges)", charger: {
                    Lecture(valeur: try await modele.client!.proceduresFamille(id), horsLigne: false, horodatage: Date())
                }) { l, _ in
                    if l.isEmpty { Text(MaDiscipline.vide) }
                    ForEach(l) { p in
                        CarteProcedure(modele: modele, procedure: p) { info = $0; recharges += 1 }
                    }
                }
            } else {
                Text("Compte élève non lié.")
            }
        }
        .navigationTitle("Ma discipline")
        .masqueSiCapture()
    }
}

let ecranMaDiscipline = EcranDeclare(.maDiscipline) { EcranMaDiscipline(modele: $0.modele, eleveId: $0.me.eleveId) }

/// Écran du module (registre).
let ecranDisciplineFamille = EcranDeclare(.disciplineFamille) { EcranDisciplineFamille(modele: $0.modele) }
#endif
