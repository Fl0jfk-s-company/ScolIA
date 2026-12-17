package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.MaterialTheme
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
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.core.MODULE_PRELEVEMENTS
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.DIALOGUE_SECURISE
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.Mandat
import fr.scolia.mobile.core.Prelevements
import fr.scolia.mobile.core.SignerMandatBody
import fr.scolia.mobile.core.defiMandat
import fr.scolia.mobile.core.mesCreditsFamille
import fr.scolia.mobile.core.mesPlansPaiement
import fr.scolia.mobile.core.mesIncidentsPrelevement
import fr.scolia.mobile.core.mesMandats
import fr.scolia.mobile.core.mesPrenotifications
import fr.scolia.mobile.core.signerMandat
import kotlinx.coroutines.launch

/**
 * Prélèvements (socle 25) : mes mandats (IBAN masqué), signature par passkey après lecture du texte exact, et les annonces
 * reçues avant chaque prélèvement. Créer un mandat, changer de compte ou révoquer reste sur le web (D-003). Aucune lecture
 * ni écriture ne passe par le cache hors ligne (données financières).
 */
@Composable
fun EcranPrelevements(modele: AppModele) {
    val client = modele.client!!
    var version by remember { mutableIntStateOf(0) }
    var aSigner by remember { mutableStateOf<Mandat?>(null) }
    val courant = aSigner
    if (courant != null) {
        EcranSignatureMandat(modele, courant, retour = { aSigner = null; version++ })
        return
    }
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Prélèvements")
        Chargeur(version, modele::sessionPerdue, {
            val trio = Triple(client.mesMandats(), client.mesPrenotifications(), client.mesIncidentsPrelevement())
            Lecture(Triple(trio, runCatching { client.mesCreditsFamille() }.getOrDefault(emptyList()), runCatching { client.mesPlansPaiement() }.getOrDefault(emptyList())), false, System.currentTimeMillis())
        }) { (trio, credits, plans), _ ->
            val (mandats, annonces, incidents) = trio
            val n = Prelevements.aSigner(mandats)
            if (n > 0) Text("$n mandat(s) à signer.", Modifier.testTag("prelevements-a-signer"), color = MaterialTheme.colorScheme.error)
            val vivants = Prelevements.vivants(mandats)
            Text("Mes mandats", style = MaterialTheme.typography.titleMedium, modifier = Modifier.padding(top = 8.dp))
            if (vivants.isEmpty()) Text("Aucun mandat de prélèvement. La création se fait sur le site web.", Modifier.testTag("mandats-vide"))
            vivants.forEach { m ->
                Card(Modifier.fillMaxWidth().testTag("mandat-${m.id}")) {
                    Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                        Text("Mandat ${m.rum}", style = MaterialTheme.typography.titleMedium)
                        Text("${Prelevements.libelleStatut(m.statut)} — ${Prelevements.libelleOrigine(m.origine)}")
                        Text("Compte ${m.ibanMasque} (${m.titulaire})", color = MaterialTheme.colorScheme.onSurfaceVariant)
                        if (m.aResigner) Text("Ce mandat reste valable ; signez-le en ligne pour en conserver la preuve.")
                        if (Prelevements.asigner(m)) {
                            Button(onClick = { aSigner = m }, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("mandat-signer-${m.id}")) {
                                Text("Lire et signer")
                            }
                        }
                    }
                }
            }
            if (incidents.isNotEmpty()) {
                Text("Incidents de prélèvement", style = MaterialTheme.typography.titleMedium, modifier = Modifier.padding(top = 8.dp))
                incidents.forEach { i ->
                    Card(Modifier.fillMaxWidth().testTag("incident-${i.id}")) {
                        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                            Text("${Prelevements.libelleIncident(i.nature)} — ${Prelevements.euros(i.montantCentimes)}", style = MaterialTheme.typography.titleMedium)
                            Text(i.explication)
                            Text(Prelevements.libelleSuite(i.suite), color = MaterialTheme.colorScheme.onSurfaceVariant)
                        }
                    }
                }
            }
            if (credits.isNotEmpty()) {
                Text("Mes crédits", style = MaterialTheme.typography.titleMedium, modifier = Modifier.padding(top = 8.dp))
                credits.forEach { c ->
                    Card(Modifier.fillMaxWidth().testTag("credit-${c.id}")) {
                        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                            Text("${Prelevements.euros(c.resteCentimes)} — ${c.libelleOrigine}", style = MaterialTheme.typography.titleMedium)
                            c.remboursements.forEach { r ->
                                Text("Remboursement de ${Prelevements.euros(r.montantCentimes)} : ${Prelevements.libelleRemboursement(r.statut)}", color = MaterialTheme.colorScheme.onSurfaceVariant)
                            }
                            if (c.resteCentimes > 0) Text("Pour imputer ce crédit sur une pièce ou demander son remboursement, rendez-vous sur le site web.")
                        }
                    }
                }
            }
            val plansVisibles = Prelevements.plansVisibles(plans)
            if (plansVisibles.isNotEmpty()) {
                Text("Mon plan de paiement", style = MaterialTheme.typography.titleMedium, modifier = Modifier.padding(top = 8.dp))
                plansVisibles.forEach { p ->
                    Card(Modifier.fillMaxWidth().testTag("plan-${p.id}")) {
                        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                            Text("${Prelevements.euros(p.totalCentimes)} en ${p.nbEcheances} mensualités — ${p.foyer}", style = MaterialTheme.typography.titleMedium)
                            Text(Prelevements.libellePlan(p.statut))
                            p.echeances.forEach { Text("${it.dateEcheance} : ${Prelevements.euros(it.montantCentimes)}", color = MaterialTheme.colorScheme.onSurfaceVariant) }
                        }
                    }
                }
            }
            Text("Prélèvements annoncés", style = MaterialTheme.typography.titleMedium, modifier = Modifier.padding(top = 8.dp))
            val actives = Prelevements.actives(annonces)
            if (actives.isEmpty()) Text("Aucun prélèvement annoncé pour le moment.", Modifier.testTag("annonces-vide"))
            actives.forEach { p ->
                Card(Modifier.fillMaxWidth().testTag("annonce-${p.id}")) {
                    Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                        Text("${Prelevements.libelleNature(p.nature)} — ${Prelevements.euros(Prelevements.total(p))}", style = MaterialTheme.typography.titleMedium)
                        p.echeances.forEach { Text(Prelevements.ligne(it)) }
                    }
                }
            }
        }
    }
}

@Composable
private fun EcranSignatureMandat(modele: AppModele, m: Mandat, retour: () -> Unit) {
    val client = modele.client!!
    var texte by remember { mutableStateOf<String?>(null) }
    var defiId by remember { mutableStateOf<String?>(null) }
    var options by remember { mutableStateOf<kotlinx.serialization.json.JsonObject?>(null) }
    var confirmer by remember { mutableStateOf(false) }
    var envoi by remember { mutableStateOf(false) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var resultat by remember { mutableStateOf<String?>(null) }
    val portee = rememberCoroutineScope()

    fun erreurDe(e: Exception) {
        when (e) {
            is ErreurApi.NonAuthentifie -> modele.sessionPerdue()
            is ErreurApi.AppliTropAncienne -> MiseAJour.exiger(e.message)
            is ErreurApi.HorsLigne -> erreur = Prelevements.MESSAGE_COUPURE
            else -> erreur = e.message
        }
    }

    fun lire() {
        envoi = true
        portee.launch {
            erreur = null
            try {
                val d = client.defiMandat(m.id)
                texte = d.texte
                defiId = d.defiId
                options = d.options
            } catch (e: kotlinx.coroutines.CancellationException) {
                throw e
            } catch (e: Exception) {
                erreurDe(e)
            } finally {
                envoi = false
            }
        }
    }

    fun signer() {
        val d = defiId ?: return
        val o = options ?: return
        envoi = true
        portee.launch {
            erreur = null
            try {
                val credential = modele.signerDefi(o)
                val corps = SignerMandatBody(d, credential)
                modele.cles.executer(Prelevements.intentionSigner(m.id, d)) { k -> client.signerMandat(m.id, corps, k) }
                resultat = "Mandat signé. Une preuve est conservée."
            } catch (e: kotlinx.coroutines.CancellationException) {
                throw e
            } catch (e: Exception) {
                erreurDe(e)
            } finally {
                envoi = false
                confirmer = false
            }
        }
    }

    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        TextButton(onClick = retour, modifier = Modifier.heightIn(min = 48.dp)) { Text("‹ Prélèvements") }
        Titre("Mandat ${m.rum}")
        Text("Compte ${m.ibanMasque} (${m.titulaire})")
        val r = resultat
        if (r != null) {
            Card(Modifier.fillMaxWidth().semantics { liveRegion = LiveRegionMode.Polite }.testTag("mandat-resultat")) {
                Text(r, Modifier.padding(16.dp), style = MaterialTheme.typography.titleMedium)
            }
            Button(onClick = retour, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp)) { Text("Retour aux prélèvements") }
            return@Column
        }
        val t = texte
        if (t == null) {
            Text("Vous allez lire l'autorisation de prélèvement, puis la signer avec votre passkey.")
            MessageErreur(erreur)
            Button(onClick = { lire() }, enabled = !envoi, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("mandat-lire")) {
                Text("Lire l'autorisation")
            }
        } else {
            Text(t, Modifier.testTag("mandat-texte"))
            MessageErreur(erreur)
            Button(onClick = { confirmer = true }, enabled = !envoi, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("mandat-signer")) {
                Text("Signer avec ma passkey")
            }
        }
    }

    if (confirmer) {
        AlertDialog(
            properties = DIALOGUE_SECURISE,
            onDismissRequest = { if (!envoi) confirmer = false },
            title = { Text("Signer ce mandat ?") },
            text = { Text("Vous autorisez les prélèvements sur le compte ${m.ibanMasque}. Vous pourrez le révoquer à tout moment sur le site web.") },
            confirmButton = { TextButton(enabled = !envoi, modifier = Modifier.testTag("mandat-confirmer"), onClick = { signer() }) { Text("Signer") } },
            dismissButton = { TextButton(enabled = !envoi, onClick = { confirmer = false }) { Text("Annuler") } },
        )
    }
}

val ecranPrelevements = EcranDeclare(MODULE_PRELEVEMENTS) { m, _, _ -> EcranPrelevements(m) }
