#if os(iOS)
import ScolIACore
import SwiftUI

let ecranArretPaie = EcranDeclare(.arretPaie) { EcranArretPaie(modele: $0.modele) }

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

/// « Arrêté de la paie » (socle 49, RH-M1), miroir d'`ArretPaie.kt` : les périodes, le résumé des anomalies du mois, le
/// motif d'une anomalie et l'arrêt de la période. Le serveur décide de tout (droit `paie.arreter`, anomalie bloquante non
/// motivée, refus de toucher à sa propre paie) ; la réouverture, le calcul, les bulletins et la DSN restent sur le web.
struct EcranArretPaie: View {
    let modele: AppModele
    @State private var version = 0
    @State private var message: String?

    var body: some View {
        List {
            if let message { Text(message).font(Academie.police(.footnote)) }
            Chargeur(modele: modele, cle: "arret-paie-\(version)", charger: { direct(try await modele.client!.paiePeriodes()) }) { l, _ in
                if l.isEmpty { Text(ArretPaie.aucunePeriode) }
                ForEach(ArretPaie.trier(l).prefix(4)) { p in PeriodeVue(modele: modele, p: p, termine: fini) }
            }
        }
        .navigationTitle("Arrêté de la paie")
    }

    private func fini(_ retour: String?) {
        message = retour
        version += 1
    }
}

private struct PeriodeVue: View {
    let modele: AppModele
    let p: PeriodePaie
    let termine: (String?) -> Void
    @State private var dialogue = false
    @State private var envoi = false

    var body: some View {
        Section("\(ArretPaie.moisEnLettres(p.mois)) · \(ArretPaie.libelleEtat(p.etat))") {
            if p.etat == "ouverte" {
                Chargeur(modele: modele, cle: "arret-paie-controles-\(p.id)", charger: { direct(try await modele.client!.paieControles(p.id)) }) { anomalies, _ in
                    Text(ArretPaie.resume(anomalies))
                    ForEach(anomalies) { a in AnomalieVue(modele: modele, p: p, a: a, termine: termine) }
                    Button("Arrêter la période") { dialogue = true }
                        .disabled(!ArretPaie.arretable(p, anomalies) || envoi)
                        .frame(minHeight: 44)
                        .accessibilityIdentifier("arret-paie-\(p.id)")
                }
            }
        }
        .alert("Arrêter \(ArretPaie.moisEnLettres(p.mois)) ?", isPresented: $dialogue) {
            Button("Arrêter") { Task { await arreter() } }
            Button("Annuler", role: .cancel) {}
        } message: {
            Text(ArretPaie.avertissementArret)
        }
    }

    private func arreter() async {
        envoi = true
        defer { envoi = false }
        var retour: String? = ArretPaie.arretee
        do {
            _ = try await modele.cles.executer(ArretPaie.intention("arret", p.id)) { k in try await modele.client!.paieArreter(p.id, cle: k) }
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let msg) {
            modele.miseAJourRequise = msg
        } catch {
            retour = error.localizedDescription
        }
        termine(retour)
    }
}

private struct AnomalieVue: View {
    let modele: AppModele
    let p: PeriodePaie
    let a: AnomaliePaie
    let termine: (String?) -> Void
    @State private var saisie = false
    @State private var motif = ""
    @State private var envoi = false

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            Ligne(titre: a.message, detail: ArretPaie.libelleGravite(a.gravite), droite: a.motivee ? "Motivée" : "À motiver")
            if a.gravite == "bloquante" && !a.motivee {
                if saisie {
                    Text(ArretPaie.aideMotif).font(Academie.police(.footnote))
                    TextField("Motif", text: $motif, axis: .vertical).lineLimit(2...6)
                    Button("Enregistrer le motif") { Task { await motiver() } }
                        .disabled(!ArretPaie.motifValide(motif) || envoi)
                        .frame(minHeight: 44)
                } else {
                    Button("Motiver cette anomalie") { saisie = true }
                        .frame(minHeight: 44)
                        .accessibilityIdentifier("arret-motiver-\(a.code)")
                }
            }
        }
    }

    private func motiver() async {
        envoi = true
        defer { envoi = false }
        var retour: String?
        do {
            try await modele.cles.executer(ArretPaie.intention("motif-\(a.code)-\(a.salarieId)", p.id)) { k in try await modele.client!.paieMotiverAnomalie(p.id, a, motif: motif, cle: k) }
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let msg) {
            modele.miseAJourRequise = msg
        } catch {
            retour = error.localizedDescription
        }
        saisie = false
        termine(retour)
    }
}
#endif
