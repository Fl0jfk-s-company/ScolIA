package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.FacturesFamille
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.MODULE_FACTURES
import fr.scolia.mobile.core.financesFamille
import fr.scolia.mobile.core.paiementsFamille

/** Mes factures (socle 24), en lecture seule : solde, factures, prochaines échéances, reçus de paiement (socle 25 P10), mandats. Rien en cache hors ligne. */
@Composable
fun EcranFactures(modele: AppModele) {
    val client = modele.client!!
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Mes factures")
        Chargeur("factures-famille", modele::sessionPerdue, {
            Lecture(client.financesFamille(), false, System.currentTimeMillis())
        }) { espace, _ ->
            if (espace.comptes.isEmpty()) Text("Aucun compte de facturation à votre nom.", Modifier.testTag("factures-vide"))
            espace.comptes.forEach { c ->
                Titre(c.foyer)
                Text(FacturesFamille.solde(c), Modifier.testTag("factures-solde"))
                FacturesFamille.prochaines(c).forEach { e ->
                    Ligne(
                        "${e.factureNumero} · ${e.echeance.libelle}", FacturesFamille.detailEcheance(e),
                        droite = FacturesFamille.date(e.echeance.dateEcheance), modifier = Modifier.testTag("factures-echeance"),
                    )
                }
                FacturesFamille.visibles(c.factures).forEach { f ->
                    Ligne(
                        "${f.numero} · ${f.libelle}", FacturesFamille.detailFacture(f),
                        modifier = Modifier.testTag("facture-${f.id}"),
                    )
                    HorizontalDivider()
                }
                FacturesFamille.anneesProposees(c).firstOrNull()?.let { annee ->
                    Titre("Reçus de paiement $annee")
                    Chargeur("paiements-${c.foyerId}-$annee", modele::sessionPerdue, {
                        Lecture(client.paiementsFamille(c.foyerId, annee), false, System.currentTimeMillis())
                    }) { p, _ ->
                        if (p.paiements.isEmpty()) Text("Aucun paiement enregistré cette année.", Modifier.testTag("paiements-vide"))
                        p.paiements.forEach { x ->
                            Ligne(
                                "${x.factureNumero} · ${FacturesFamille.euros(x.montantCentimes)}", FacturesFamille.detailPaiement(x),
                                droite = FacturesFamille.date(x.date), modifier = Modifier.testTag("paiement-${x.id}"),
                            )
                        }
                        if (p.paiements.isNotEmpty()) Text("Total payé : ${FacturesFamille.euros(p.totalCentimes)}", Modifier.testTag("paiements-total"))
                    }
                }
                c.mandats.forEach { m ->
                    Text("Mandat ${m.rum} · ${m.ibanMasque} · ${m.titulaire}", style = MaterialTheme.typography.bodySmall)
                }
            }
        }
        Text(FacturesFamille.MENTION_WEB, color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}

/** Écran du module (registre). */
val ecranFactures = EcranDeclare(MODULE_FACTURES) { m, _, _ -> EcranFactures(m) }
