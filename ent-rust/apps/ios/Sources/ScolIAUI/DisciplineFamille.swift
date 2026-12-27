#if os(iOS)
import ScolIACore
import SwiftUI

/// Vie scolaire de l'enfant (socle 20), miroir de `DisciplineFamille.kt`, en lecture seule : punitions et retenues,
/// procédures disciplinaires, suivis éducatifs. Contester une punition se fait ici ; observations et signatures sur le web.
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
                        Chargeur(modele: modele, cle: "procedures-\(enfant.id)", charger: {
                            Lecture(valeur: try await modele.client!.proceduresFamille(enfant.id), horsLigne: false, horodatage: Date())
                        }) { l, _ in
                            if l.isEmpty { Text("Aucune procédure pour \(enfant.prenom).") }
                            ForEach(l) { p in
                                VStack(alignment: .leading) {
                                    Ligne(titre: "Procédure disciplinaire", detail: DisciplineFamille.detailProcedure(p))
                                    ForEach(DisciplineFamille.complementsProcedure(p), id: \.self) { Text($0).font(Academie.police(.footnote)).foregroundStyle(.secondary) }
                                }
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

/// Ma discipline (élève) : les procédures adressées à l'élève, seule donnée que le serveur lui sert.
struct EcranMaDiscipline: View {
    let modele: AppModele
    let eleveId: String?

    var body: some View {
        List {
            Section { Text(MaDiscipline.perimetre).font(Academie.police(.subheadline)) }
            if let id = eleveId {
                Chargeur(modele: modele, cle: "mes-procedures-\(id)", charger: {
                    Lecture(valeur: try await modele.client!.proceduresFamille(id), horsLigne: false, horodatage: Date())
                }) { l, _ in
                    if l.isEmpty { Text(MaDiscipline.vide) }
                    ForEach(l) { p in
                        VStack(alignment: .leading) {
                            Ligne(titre: "Procédure disciplinaire", detail: DisciplineFamille.detailProcedure(p))
                            ForEach(DisciplineFamille.complementsProcedure(p), id: \.self) { Text($0).font(Academie.police(.footnote)).foregroundStyle(.secondary) }
                        }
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
