package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.DIALOGUE_SECURISE
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.DetailFactureAViser
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.FactureAViser
import fr.scolia.mobile.core.FacturesAViser
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.bonAPayerFacture
import fr.scolia.mobile.core.detailFactureAViser
import fr.scolia.mobile.core.facturesAViser
import fr.scolia.mobile.core.ouvrirLitigeFacture
import kotlinx.coroutines.launch

/** Déclaration de l'écran « Factures à viser » (une ligne dans [RegistreEcrans]). */
val ecranFacturesAViser = EcranDeclare(FacturesAViser.MODULE) { m, _, _ -> EcranFacturesAViser(m) }

// Factures fournisseurs à viser (socle 48, CG-M1, lot CG6) : les factures rapprochées (premier visa) et celles qui attendent le
// visa de la direction, avec le détail et le rapprochement à la commande. Le serveur décide de tout (droits, seuil de direction,
// séparation des tâches). Le dépôt, les écarts, les paiements et les écritures restent sur le web.

private fun <T> directFactures(v: T): Lecture<T> = Lecture(v, false, System.currentTimeMillis())

private suspend fun <T> ouvertSinonFactures(vide: T, lire: suspend () -> T): T =
    try { lire() } catch (e: ErreurApi.Interdit) { vide } catch (e: ErreurApi.Introuvable) { vide }

@Composable
fun EcranFacturesAViser(modele: AppModele) {
    var version by remember { mutableIntStateOf(0) }
    var message by remember { mutableStateOf<String?>(null) }
    val fini: (String?) -> Unit = { message = it; version++ }
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        message?.let { Text(it, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.error) }
        Chargeur("factures-a-viser-$version", modele::sessionPerdue, {
            directFactures(ouvertSinonFactures(emptyList<FactureAViser>()) {
                FacturesAViser.ETATS_A_VISER.flatMap { modele.client!!.facturesAViser(it) }
            })
        }) { l, _ ->
            Titre("Factures à viser")
            if (l.isEmpty()) Text("Aucune facture à viser.")
            l.forEach { f -> FactureVue(modele, f, fini) }
        }
        Text("Le dépôt, les écarts, les paiements et les écritures se font sur le web.", style = MaterialTheme.typography.bodySmall)
    }
}

@Composable
private fun FactureVue(modele: AppModele, f: FactureAViser, termine: (String?) -> Unit) {
    var detail by remember(f.id) { mutableStateOf<DetailFactureAViser?>(null) }
    var envoi by remember(f.id) { mutableStateOf(false) }
    var visa by remember(f.id) { mutableStateOf(false) }
    var litige by remember(f.id) { mutableStateOf(false) }
    var motif by remember(f.id) { mutableStateOf("") }
    val portee = rememberCoroutineScope()

    /** Exécute un appel d'écriture et ramène le message d'erreur éventuel ; la session perdue est gérée ici. */
    fun lancer(action: suspend () -> Unit) {
        envoi = true
        portee.launch {
            var retour: String? = null
            try {
                action()
            } catch (e: ErreurApi.NonAuthentifie) {
                modele.sessionPerdue()
            } catch (e: ErreurApi.AppliTropAncienne) {
                MiseAJour.exiger(e.message)
            } catch (e: kotlinx.coroutines.CancellationException) {
                throw e
            } catch (e: Exception) {
                retour = e.message ?: "L'opération n'a pas été enregistrée."
            }
            envoi = false
            visa = false
            litige = false
            termine(retour)
        }
    }

    Ligne("${f.fournisseurNom} · ${f.numero}", "${FacturesAViser.montant(f)} TTC · échéance ${FacturesAViser.jour(f.dateEcheance)}", FacturesAViser.libelleEtat(f.etat))
    if (f.referenceFournisseur.isNotEmpty()) Text("Réf. fournisseur ${f.referenceFournisseur}", style = MaterialTheme.typography.bodySmall)
    OutlinedButton(
        enabled = !envoi,
        modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("facture-detail-${f.id}"),
        onClick = {
            if (detail != null) {
                detail = null
            } else {
                envoi = true
                portee.launch {
                    var retour: String? = null
                    try {
                        detail = modele.client!!.detailFactureAViser(f.id)
                    } catch (e: ErreurApi.NonAuthentifie) {
                        modele.sessionPerdue()
                    } catch (e: kotlinx.coroutines.CancellationException) {
                        throw e
                    } catch (e: Exception) {
                        retour = e.message ?: "La facture n'a pas pu être lue."
                    }
                    envoi = false
                    if (retour != null) termine(retour)
                }
            }
        },
    ) { Text(if (detail != null) "Masquer le détail" else "Voir le détail") }
    detail?.let { d ->
        d.lignes.forEach { l -> Text("${l.designation} × ${l.quantite} · ${fr.scolia.mobile.core.Bourses.euros(l.totalHtCentimes)} HT", style = MaterialTheme.typography.bodySmall) }
        d.rapprochement?.let { Text(FacturesAViser.libelleRapprochement(it), style = MaterialTheme.typography.bodySmall) }
    }
    if (FacturesAViser.visable(f)) {
        OutlinedButton(
            enabled = !envoi,
            modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("facture-visa-${f.id}"),
            onClick = { visa = true },
        ) { Text(FacturesAViser.libelleVisa(f)) }
        OutlinedButton(
            enabled = !envoi,
            modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("facture-litige-${f.id}"),
            onClick = { litige = true },
        ) { Text("Ouvrir un litige") }
    }
    if (visa) {
        AlertDialog(
            properties = DIALOGUE_SECURISE,
            onDismissRequest = { if (!envoi) visa = false },
            title = { Text("Bon à payer ${f.numero}") },
            text = { Text("Donner le bon à payer de ${FacturesAViser.montant(f)} TTC à ${f.fournisseurNom} ? Le serveur vérifie vos droits et que vous n'avez pas déposé cette facture.") },
            confirmButton = {
                TextButton(
                    enabled = !envoi,
                    onClick = { lancer { modele.cles.executer(FacturesAViser.intention("bap", f.id)) { k -> modele.client!!.bonAPayerFacture(f.id, k) } } },
                ) { Text("Confirmer") }
            },
            dismissButton = { TextButton(enabled = !envoi, onClick = { visa = false }) { Text("Annuler") } },
        )
    }
    if (litige) {
        val corps = FacturesAViser.litige(motif)
        AlertDialog(
            properties = DIALOGUE_SECURISE,
            onDismissRequest = { if (!envoi) litige = false },
            title = { Text("Litige sur ${f.numero}") },
            text = {
                OutlinedTextField(
                    motif, { motif = it.take(500) },
                    label = { Text("Motif (obligatoire)") },
                    modifier = Modifier.fillMaxWidth().testTag("facture-litige-motif"),
                )
            },
            confirmButton = {
                TextButton(
                    enabled = !envoi && corps != null,
                    onClick = {
                        val b = corps ?: return@TextButton
                        lancer { modele.cles.executer(FacturesAViser.intention("litige", f.id)) { k -> modele.client!!.ouvrirLitigeFacture(f.id, b, k) } }
                    },
                ) { Text("Ouvrir") }
            },
            dismissButton = { TextButton(enabled = !envoi, onClick = { litige = false }) { Text("Annuler") } },
        )
    }
    HorizontalDivider()
}
