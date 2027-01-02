#if os(iOS)
import ScolIACore
import SwiftUI

let ecranChangementScolarite = EcranDeclare(.changementScolarite) { EcranChangementScolarite(modele: $0.modele, me: $0.me, espace: $0.espace) }

/// Miroir de `ChangementScolarite.kt`.
struct EcranChangementScolarite: View {
    let modele: AppModele
    let me: Me
    let espace: Espace

    var body: some View {
        Group {
            if espace.profil == .famille {
                AvecEnfants(modele: modele) { e in DossierChangement(modele: modele, eleveId: e.id) }
            } else if let id = me.eleveId {
                DossierChangement(modele: modele, eleveId: id)
            } else {
                Text("Aucun dossier d'élève n'est rattaché à ce compte.")
            }
        }
        .navigationTitle("Classe et options")
    }
}

private struct DossierChangement: View {
    let modele: AppModele
    let eleveId: String

    var body: some View {
        List {
            Text("La demande est étudiée par le professeur principal puis décidée par la direction.").font(Academie.police(.footnote))
            Chargeur(modele: modele, cle: "changement-\(eleveId)", charger: { () async throws -> Lecture<([DemandeChangement], ContexteChangement)?> in
                let c = modele.client!
                do {
                    let lu = (try await c.demandesChangement(eleveId), try await c.contexteChangement(eleveId))
                    return Lecture(valeur: lu, horsLigne: false, horodatage: Date())
                } catch ErreurApi.interdit, ErreurApi.introuvable {
                    return Lecture(valeur: nil, horsLigne: false, horodatage: Date())
                }
            }) { lu, recharger in
                if let (demandes, contexte) = lu {
                    ForEach(demandes) { d in
                        VStack(alignment: .leading) {
                            Ligne(titre: ChangementScolarite.libelleObjet(d), detail: ChangementScolarite.libelleEtat(d))
                            Text(d.motif).font(Academie.police(.footnote))
                            if d.etat == "deposee" {
                                BoutonEnvoi(modele: modele, id: "changement-retrait-\(d.id)", libelle: "Retirer ma demande",
                                            intention: ChangementScolarite.intentionRetrait(d.id), fait: "Demande retirée.") { k in
                                    try await modele.client!.retirerChangement(d.id, cle: k)
                                    recharger()
                                }
                            }
                        }
                    }
                    if ChangementScolarite.peutDeposer(demandes) {
                        FormulaireChangement(modele: modele, eleveId: eleveId, contexte: contexte, fait: recharger)
                    }
                } else {
                    Text("Cette demande n'est pas ouverte sur ce compte.")
                }
            }
        }
    }
}

private struct FormulaireChangement: View {
    let modele: AppModele
    let eleveId: String
    let contexte: ContexteChangement
    let fait: () -> Void
    @State private var nature = "enseignement"
    @State private var retrait: String?
    @State private var ajout: String?
    @State private var motif = ""

    var body: some View {
        Section("Nouvelle demande") {
            Picker("Je demande", selection: $nature) {
                Text("Un changement d'enseignement").tag("enseignement")
                Text("Un changement de classe").tag("classe")
            }
            if nature == "enseignement" {
                Picker("Arrêter", selection: $retrait) {
                    Text("Aucun").tag(String?.none)
                    ForEach(contexte.suivis) { Text($0.libelle).tag(String?.some($0.id)) }
                }
                Picker("Suivre", selection: $ajout) {
                    Text("Aucun").tag(String?.none)
                    ForEach(contexte.offres) { Text($0.libelle).tag(String?.some($0.id)) }
                }
            }
            TextField("Pourquoi ce changement ?", text: $motif, axis: .vertical).frame(minHeight: 44)
            if let depot = ChangementScolarite.depot(eleveId, nature: nature, ajout: ajout, retrait: retrait, motif: motif) {
                BoutonEnvoi(modele: modele, id: "changement-envoi-\(eleveId)", libelle: "Envoyer la demande",
                            intention: ChangementScolarite.intentionDepot(depot), fait: "Demande envoyée.") { k in
                    try await modele.client!.deposerChangement(depot, cle: k)
                    fait()
                }
            }
        }
    }
}
#endif
