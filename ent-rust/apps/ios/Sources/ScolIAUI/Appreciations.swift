#if os(iOS)
import ScolIACore
import SwiftUI

let ecranAppreciations = EcranDeclare(.appreciations) { EcranAppreciations(modele: $0.modele) }

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

private func ouvertSinon<T>(_ vide: T, _ lire: () async throws -> T) async throws -> T {
    do { return try await lire() } catch ErreurApi.interdit { return vide } catch ErreurApi.introuvable { return vide }
}

// Appréciations de bulletin par cours (socle 21, V6), miroir de `Appreciations.kt` (Android) : cours → période → chaque élève avec sa
// moyenne du cours à côté ; écrire l'appréciation (brouillon ou validée). Le serveur juge le droit sur le cours, la fenêtre de la
// période, la longueur et les versions ; ses avertissements de cohérence sont affichés tels quels. Appréciation générale, banque de
// phrases, aide à la rédaction et historique : web. Rien en cache hors ligne.

struct EcranAppreciations: View {
    let modele: AppModele
    @State private var cours: EnseignementEva?
    @State private var periode: PeriodeEva?
    @State private var message: String?
    @State private var avertissements: [String] = []

    var body: some View {
        List {
            if let m = message { Section { Text(m).font(Academie.police(.headline)) } }
            if !avertissements.isEmpty {
                Section { ForEach(avertissements, id: \.self) { Text("À vérifier : \($0)").foregroundStyle(.red) } }
            }
            Chargeur(modele: modele, cle: "appreciations-cours", charger: {
                direct(try await ouvertSinon([EnseignementEva]()) { try await modele.client!.evaEnseignements() })
            }) { l, _ in
                Section("Mes cours") {
                    if l.isEmpty { Text("Aucun cours à afficher.") }
                    ForEach(l) { e in
                        Button {
                            cours = e
                            periode = nil
                            message = nil
                            avertissements = []
                        } label: {
                            Ligne(titre: e.libelle, droite: cours?.coursId == e.coursId ? "✓" : nil)
                        }
                        .frame(minHeight: 44)
                        .accessibilityIdentifier("appreciation-cours-\(e.coursId)")
                    }
                }
            }
            if let c = cours {
                Chargeur(modele: modele, cle: "appreciations-periodes-\(c.coursId)", charger: {
                    direct(try await ouvertSinon([PeriodeEva]()) { try await modele.client!.evaPeriodes(coursId: c.coursId) })
                }) { periodes, _ in
                    let choisie = periode ?? SuiviEvaluations.periodeParDefaut(periodes, jour: jourParis())
                    Section("Période") {
                        ForEach(periodes) { p in
                            Button {
                                periode = p
                                message = nil
                                avertissements = []
                            } label: { Ligne(titre: p.libelle, droite: choisie?.id == p.id ? "✓" : nil) }
                                .frame(minHeight: 44)
                                .accessibilityIdentifier("appreciation-periode-\(p.id)")
                        }
                    }
                    if let p = choisie {
                        SerieVue(modele: modele, c: c, p: p, message: $message, avertissements: $avertissements)
                    }
                }
            }
            Section { Text(Appreciations.resteWeb).font(Academie.police(.footnote)) }
        }
        .navigationTitle("Appréciations de bulletin")
        .masqueSiCapture()
    }

    private func jourParis() -> String {
        var cal = Calendar(identifier: .gregorian)
        cal.timeZone = TimeZone(identifier: "Europe/Paris") ?? .current
        let p = cal.dateComponents([.year, .month, .day], from: Date())
        return String(format: "%04d-%02d-%02d", p.year ?? 1970, p.month ?? 1, p.day ?? 1)
    }
}

private struct SerieVue: View {
    let modele: AppModele
    let c: EnseignementEva
    let p: PeriodeEva
    @Binding var message: String?
    @Binding var avertissements: [String]
    @State private var cible: LigneSerieAppreciation?
    @State private var texte = ""
    @State private var envoi = false
    @State private var erreur: String?

    var body: some View {
        Chargeur(modele: modele, cle: "appreciations-\(c.coursId)-\(p.id)", charger: {
            direct(try await modele.client!.serieAppreciations(coursId: c.coursId, periodeId: p.id))
        }) { s, recharger in
            // La feuille est posée sur cette seule section (pas sur un groupe de sections).
            Section(s.libelle) {
                Text(Appreciations.resume(s)).accessibilityIdentifier("appreciation-resume")
                ForEach(s.eleves) { l in
                    VStack(alignment: .leading, spacing: 4) {
                        HStack {
                            Text(Appreciations.nomComplet(l)).font(Academie.police(.headline))
                            Spacer()
                            Text("Moy. \(Appreciations.moyenne(l))")
                        }
                        Text(Appreciations.libelleEtat(l)).font(Academie.police(.footnote)).foregroundStyle(.secondary)
                        let t = Appreciations.texteInitial(l)
                        if !t.isEmpty { Text(t) }
                        ForEach(l.controles, id: \.message) { Text("À vérifier : \($0.message)").font(Academie.police(.footnote)).foregroundStyle(.red) }
                        if Appreciations.peutEcrire(s, l) {
                            Button(t.isEmpty ? "Écrire l'appréciation" : "Modifier l'appréciation") {
                                texte = t
                                erreur = nil
                                cible = l
                            }
                            .buttonStyle(.borderless).disabled(envoi)
                            .accessibilityIdentifier("appreciation-ecrire-\(l.eleveId)")
                        }
                    }
                }
            }
            .sheet(item: $cible) { l in
                let limite = Appreciations.limite(s, l)
                NavigationStack {
                    Form {
                        Section(Appreciations.nomComplet(l)) {
                            TextField("Appréciation", text: $texte, axis: .vertical).lineLimit(4...10)
                                .accessibilityIdentifier("appreciation-texte")
                            if limite > 0 { Text("\(Appreciations.nettoyer(texte).count) / \(limite)").font(Academie.police(.caption)) }
                            if let e = erreur { MessageErreur(texte: e) }
                        }
                    }
                    .navigationTitle("Appréciation")
                    .interactiveDismissDisabled(envoi)
                    .toolbar {
                        ToolbarItem(placement: .cancellationAction) { Button("Annuler") { cible = nil }.disabled(envoi) }
                        ToolbarItemGroup(placement: .confirmationAction) {
                            Button("Brouillon") { Task { await enregistrer(s, l, valider: false, recharger) } }.disabled(envoi)
                            Button("Valider") { Task { await enregistrer(s, l, valider: true, recharger) } }.disabled(envoi)
                        }
                    }
                }
            }
        }
    }

    @MainActor
    private func enregistrer(_ s: SerieAppreciations, _ l: LigneSerieAppreciation, valider: Bool, _ recharger: () -> Void) async {
        if let faute = Appreciations.erreur(texte, limite: Appreciations.limite(s, l)) { erreur = faute; return }
        let corps = Appreciations.corps(s, l, texte: texte, valider: valider)
        envoi = true
        erreur = nil
        defer { envoi = false }
        do {
            let r = try await modele.cles.executer(Appreciations.intention(corps), famille: Appreciations.familleIntention) { (k: String) async throws -> AppreciationEnregistree in
                try await modele.client!.saisirAppreciation(corps, cle: k)
            }
            message = "\(Appreciations.nomComplet(l)) : \(Appreciations.libelleEnregistree(r))"
            avertissements = r.controles.map(\.message)
            texte = ""
            cible = nil
            recharger()
        } catch ErreurApi.nonAuthentifie {
            cible = nil
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            cible = nil
            modele.miseAJourRequise = m
        } catch ErreurApi.interdit {
            erreur = Appreciations.refus
        } catch ErreurApi.refus(let statut, _) where statut == 409 {
            erreur = Appreciations.conflit
        } catch {
            erreur = error.localizedDescription
        }
    }
}
#endif
