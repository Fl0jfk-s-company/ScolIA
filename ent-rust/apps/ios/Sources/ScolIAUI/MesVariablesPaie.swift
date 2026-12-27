#if os(iOS)
import ScolIACore
import SwiftUI

/// « Mes variables de paie », ouvert depuis « Mon compte » (socle 49, RH-M1) : les éléments variables du mois qui me
/// concernent, et la contestation d'une variable tant que le mois est ouvert. Réservé au personnel ; quelqu'un sans dossier
/// RH (le serveur répond « introuvable ») voit un message neutre. Jamais mis en cache hors ligne (données de paie).
/// Aucune rémunération n'est affichée.
struct EcranMesVariablesPaie: View {
    let modele: AppModele
    @State private var periodes: [MaPeriodePaie]?
    @State private var variables: [String: [MaVariablePaie]] = [:]
    @State private var sansDossier = false
    @State private var erreur: String?
    @State private var confirmation: String?
    @State private var aContester: MaVariablePaie?
    @State private var motif = ""
    @State private var cle = UUID().uuidString
    @State private var occupe = false
    @State private var rechargement = 0

    var body: some View {
        List {
            if let e = erreur { Section { MessageErreur(texte: e) } }
            if let c = confirmation { Section { Text(c).font(Academie.police(.footnote)) } }
            if sansDossier {
                Section { Text("Votre dossier RH n'est pas encore ouvert. Voyez le secrétariat.") }
            } else if let periodes {
                if periodes.isEmpty { Section { Text(PaieVariables.aucuneVariable).font(Academie.police(.footnote)) } }
                ForEach(periodes.prefix(3)) { p in
                    Section("\(PaieVariables.moisEnLettres(p.mois)) · \(PaieVariables.libelleEtatPeriode(p.etat))") {
                        if p.etat != "ouverte" { Text(PaieVariables.moisArrete).font(Academie.police(.footnote)) }
                        let l = variables[p.id] ?? []
                        if l.isEmpty { Text(PaieVariables.aucuneVariable).font(Academie.police(.footnote)) }
                        ForEach(l) { v in
                            let ligne = Ligne(titre: PaieVariables.titre(v),
                                              detail: "\(PaieVariables.phraseQuantite(unite: v.unite, v.quantite)) · \(PaieVariables.libelleSource(v.sourceType))",
                                              droite: PaieVariables.libelleEtatVariable(v.etat))
                            if PaieVariables.contestable(p, v) {
                                Button { aContester = v } label: { ligne }
                                    .accessibilityHint("Contester cette variable")
                            } else {
                                ligne
                            }
                        }
                    }
                }
            } else {
                ProgressView().accessibilityLabel("Chargement")
            }
        }
        .navigationTitle("Mes variables de paie")
        .task(id: rechargement) { @MainActor in await charger() }
        .sheet(item: $aContester) { v in
            NavigationStack {
                Form {
                    Section(PaieVariables.titre(v)) {
                        Text(PaieVariables.aideContestation).font(Academie.police(.footnote))
                        TextField("Motif de la contestation", text: $motif, axis: .vertical)
                            .lineLimit(2...6)
                    }
                    Section {
                        Button("Envoyer la contestation") { Task { await envoyer(v) } }
                            .disabled(!PaieVariables.motifValide(motif) || occupe)
                    }
                }
                .navigationTitle("Contester")
                .toolbar { ToolbarItem(placement: .cancellationAction) { Button("Renoncer") { aContester = nil; motif = "" } } }
            }
        }
    }

    @MainActor
    private func charger() async {
        guard let client = modele.client else { return }
        do {
            let l = try await client.paieMesPeriodes()
            var v: [String: [MaVariablePaie]] = [:]
            for p in l.prefix(3) { v[p.id] = try await client.paieMesVariables(p.id) }
            variables = v
            periodes = l
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            modele.miseAJourRequise = m
            erreur = m
        } catch ErreurApi.introuvable, ErreurApi.interdit {
            sansDossier = true
        } catch {
            if Task.isCancelled || error is CancellationError { return }
            erreur = error.localizedDescription
        }
    }

    @MainActor
    private func envoyer(_ v: MaVariablePaie) async {
        guard let client = modele.client else { return }
        occupe = true
        defer { occupe = false }
        do {
            _ = try await client.paieContester(v.id, motif: motif, cle: cle)
            aContester = nil
            motif = ""
            cle = UUID().uuidString
            erreur = nil
            confirmation = PaieVariables.contestationEnvoyee
            rechargement += 1
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch {
            if Task.isCancelled || error is CancellationError { return }
            erreur = error.localizedDescription
        }
    }
}
#endif
