#if os(iOS)
import ScolIACore
import SwiftUI

// Relevé expliqué et discipline vus par la famille et l'élève (socles 21 V7 et 13 D3c), miroir de `Famille.kt`. Données
// sensibles : lues à chaque ouverture auprès du serveur (jamais via le cache hors ligne), contenu masqué pendant une
// recopie d'écran ; rien n'est calculé ici (moyennes, explications, statistiques, délais viennent du serveur). Un 403 se
// lit « information non disponible ».

let ecranReleve = EcranDeclare(.releve) { EcranReleve(modele: $0.modele, me: $0.me, espace: $0.espace) }

private let indisponible = "Information non disponible."

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

private func ouvertSinon<T>(_ vide: T, _ lire: () async throws -> T) async throws -> T {
    do { return try await lire() } catch ErreurApi.interdit { return vide } catch ErreurApi.introuvable { return vide }
}

private func aujourdHuiIso() -> String {
    let f = DateFormatter()
    f.calendar = Calendar(identifier: .iso8601)
    f.locale = Locale(identifier: "en_US_POSIX")
    f.dateFormat = "yyyy-MM-dd"
    return f.string(from: Date())
}

/// Masque le contenu quand l'écran est recopié ou enregistré.
private struct MasqueCaptureFamille: ViewModifier {
    @State private var capture = UIScreen.main.isCaptured
    func body(content: Content) -> some View {
        content
            .overlay { if capture { Color(.systemBackground).ignoresSafeArea().overlay { Text("Contenu masqué pendant la recopie de l'écran.").padding() } } }
            .onReceive(NotificationCenter.default.publisher(for: UIScreen.capturedDidChangeNotification)) { _ in capture = UIScreen.main.isCaptured }
    }
}

private extension View {
    func masqueSiCaptureFamille() -> some View { modifier(MasqueCaptureFamille()) }
}

// MARK: - Relevé expliqué

struct EcranReleve: View {
    let modele: AppModele
    let me: Me
    let espace: Espace

    var body: some View {
        Group {
            switch espace.profil {
            case .eleve:
                if let id = me.eleveId { ReleveEleve(modele: modele, eleveId: id) } else { Text("Compte élève non lié.") }
            case .famille:
                AvecEnfants(modele: modele) { e in
                    if e.peutVoirNotes { ReleveEleve(modele: modele, eleveId: e.id) } else { Text("Votre compte n'a pas accès aux notes de cet enfant.") }
                }
            case .personnel:
                Text(indisponible)
            }
        }
        .navigationTitle("Relevé expliqué")
        .masqueSiCaptureFamille()
    }
}

private struct ReleveEleve: View {
    let modele: AppModele
    let eleveId: String
    @State private var choisie: String?
    @State private var glossaireOuvert = false

    var body: some View {
        List {
            Chargeur(modele: modele, cle: "periodes", charger: { direct(try await ouvertSinon([PeriodeReleve]()) { try await modele.client!.periodesReleve() }) }) { periodes, _ in
                if periodes.isEmpty {
                    Text("Aucune période de notes pour le moment.")
                } else if let actuelle = periodes.first(where: { $0.id == choisie }) ?? FamilleEvaluations.periodeParDefaut(periodes, jour: aujourdHuiIso()) {
                    if periodes.count > 1 {
                        Picker("Période", selection: Binding(get: { actuelle.id }, set: { choisie = $0 })) {
                            ForEach(periodes) { Text($0.libelle).tag($0.id) }
                        }
                        .pickerStyle(.segmented)
                    }
                    Chargeur(modele: modele, cle: eleveId + actuelle.id, charger: { direct(try await modele.client!.releveExplique(eleveId, periode: actuelle.id)) }) { r, _ in
                        ContenuReleve(releve: r)
                    }
                }
            }
            Section("Ce qui vient") {
                Chargeur(modele: modele, cle: "a-venir-\(eleveId)", charger: { direct(try await modele.client!.aVenir(eleveId)) }) { a, _ in
                    ContenuAVenir(aVenir: a)
                }
            }
            Section {
                Button(glossaireOuvert ? "Masquer le glossaire" : "Comprendre les abréviations") { glossaireOuvert.toggle() }
                    .accessibilityIdentifier("glossaire-bouton")
                if glossaireOuvert { GlossaireListe(modele: modele) }
            }
        }
    }
}

private struct ContenuReleve: View {
    let releve: ReleveV7

    var body: some View {
        if releve.provisoire {
            Text(releve.mentionProvisoire ?? "Moyenne provisoire : elle peut encore changer jusqu'à l'arrêt des notes de la classe.")
                .font(Academie.police(.callout))
                .accessibilityIdentifier("releve-provisoire")
        }
        Ligne(titre: "Moyenne générale", detail: nil, droite: FamilleEvaluations.moyenne(releve.moyenneGeneraleM))
        ForEach(releve.explicationGenerale, id: \.self) { Text($0).font(Academie.police(.subheadline)) }
        if let cal = releve.calendrier {
            if let d = cal.dateArret { Text("Arrêt des notes le \(dateFr(d)).").font(Academie.police(.caption)) }
            if let d = cal.dateConseil { Text("Conseil de classe le \(dateFr(d)).").font(Academie.police(.caption)) }
        }
        if releve.matieres.isEmpty { Text("Aucune note publiée pour cette période.") }
        ForEach(releve.matieres, id: \.matiereLibelle) { m in
            Section(m.matiereLibelle) {
                Ligne(titre: m.matiereLibelle, detail: m.horsMoyenneGenerale ? "Ne compte pas dans la moyenne générale" : nil, droite: FamilleEvaluations.moyenne(m.moyenneM))
                ForEach(m.explication, id: \.self) { Text($0).font(Academie.police(.subheadline)) }
                ForEach(m.resultats) { r in
                    VStack(alignment: .leading, spacing: 2) {
                        Ligne(titre: r.titre, detail: dateFr(r.dateEval), droite: FamilleEvaluations.texteResultat(r))
                        if let c = r.commentaire, !c.isEmpty { Text(c).font(Academie.police(.subheadline)) }
                        // Des statistiques, jamais un classement : aucun rang n'existe dans les données.
                        if let s = r.stats { Text(FamilleEvaluations.phraseStats(s)).font(Academie.police(.caption)) }
                    }
                }
            }
        }
        if !releve.retirees.isEmpty {
            Section("Résultats retirés pour vérification") {
                ForEach(releve.retirees) { Ligne(titre: $0.titre, detail: "\($0.matiereLibelle) · \(dateFr($0.dateEval)) · \($0.mention)") }
            }
        }
    }
}

private struct ContenuAVenir: View {
    let aVenir: AVenir

    var body: some View {
        if FamilleEvaluations.avenirVide(aVenir) { Text("Rien d'annoncé pour les prochaines semaines.") }
        ForEach(aVenir.evaluations) { Ligne(titre: $0.titre, detail: "\($0.matiereLibelle) · le \(dateFr($0.dateEval))") }
        ForEach(aVenir.rattrapages) { r in
            VStack(alignment: .leading, spacing: 2) {
                Ligne(titre: "\(FamilleEvaluations.libelleNatureRattrapage(r.nature)) : \(r.evaluationTitre)", detail: "\(r.matiereLibelle) · \(quand(r))")
                if !r.modalite.isEmpty { Text(r.modalite).font(Academie.police(.caption)) }
                Text("À passer au plus tard le \(dateFr(r.echeance)).").font(Academie.police(.caption))
            }
        }
        ForEach(Array(aVenir.dispenses.enumerated()), id: \.offset) { _, d in
            Ligne(titre: d.libelle.isEmpty ? d.matiereLibelle : d.libelle,
                  detail: "\(d.matiereLibelle) · du \(dateFr(d.du))" + (d.au.map { " au \(dateFr($0))" } ?? ""))
        }
    }

    private func quand(_ r: RattrapageFamille) -> String {
        var t = "le \(dateFr(r.prevuLe))"
        if let h = r.heure { t += " à \(FamilleEvaluations.heureCourte(h))" }
        if let l = r.lieu, !l.isEmpty { t += " · \(l)" }
        return t
    }
}

private struct GlossaireListe: View {
    let modele: AppModele

    var body: some View {
        Chargeur(modele: modele, cle: "glossaire", charger: { direct(try await ouvertSinon([EntreeGlossaire]()) { try await modele.client!.glossaire() }) }) { liste, _ in
            ForEach(Array(Set(liste.map(\.categorie))).sorted(), id: \.self) { cat in
                Text(FamilleEvaluations.libelleCategorieGlossaire(cat)).font(Academie.police(.headline))
                ForEach(liste.filter { $0.categorie == cat }, id: \.terme) { e in
                    Ligne(titre: e.terme + (e.abreviation.isEmpty ? "" : " (\(e.abreviation))"), detail: e.definition)
                }
            }
        }
    }
}

#endif
