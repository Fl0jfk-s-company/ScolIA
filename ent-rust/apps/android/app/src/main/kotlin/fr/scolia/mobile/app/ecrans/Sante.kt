package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Checkbox
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.DIALOGUE_SECURISE
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.app.ui.dateFr
import fr.scolia.mobile.core.ArriveeBody
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.EtatConnexion
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.MouvementInfirmerie
import fr.scolia.mobile.core.PaiDeLEleve
import fr.scolia.mobile.core.Profil
import fr.scolia.mobile.core.Sante
import fr.scolia.mobile.core.enregistrerArrivee
import fr.scolia.mobile.core.fileInfirmerie
import fr.scolia.mobile.core.paiDeLEleve
import fr.scolia.mobile.core.poserIssue
import fr.scolia.mobile.core.registrePai
import kotlinx.coroutines.launch

/** Déclarations des écrans « Infirmerie » et « PAI » (une ligne chacune dans [RegistreEcrans]). */
val ecranInfirmerie = EcranDeclare(fr.scolia.mobile.core.Sante.MODULE_INFIRMERIE) { m, _, _ -> EcranInfirmerie(m) }
val ecranMonPai = EcranDeclare(fr.scolia.mobile.core.Sante.MODULE_PAI) { m, c, _ -> EcranMonPai(m, c) }

// Santé (socle 34, mobile S11). Données de santé : lues **à chaque ouverture** auprès du serveur (jamais via le cache hors
// ligne), aucun rafraîchissement automatique (chaque lecture est tracée), rien n'est conservé sur l'appareil. Le registre
// ne porte ni motif ni soin. Un 403 se lit « information non disponible », sans révéler d'existence.

private const val INDISPONIBLE_SANTE = "Information non disponible."

private fun <T> directSante(v: T): Lecture<T> = Lecture(v, false, System.currentTimeMillis())

private fun heureHm(iso: String?): String = iso?.let { if (it.length >= 16) it.substring(11, 16) else it } ?: ""

// ---------- Infirmière : file et PAI ----------

@Composable
fun EcranInfirmerie(modele: AppModele) {
    var onglet by remember { mutableIntStateOf(0) }
    // Fiche « famille et remise » ouverte : en mémoire seulement (ni sauvegarde d'état).
    var fiche by remember { mutableStateOf<MouvementInfirmerie?>(null) }
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        val ouverte = fiche
        if (ouverte != null) {
            FicheFamilleSante(modele, ouverte) { fiche = null }
        } else {
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                listOf("À l'infirmerie", "PAI", "Passages").forEachIndexed { i, t ->
                    if (i == onglet) Button(onClick = {}, modifier = Modifier.heightIn(min = 48.dp).testTag("onglet-sante-$i")) { Text(t) }
                    else OutlinedButton(onClick = { onglet = i }, modifier = Modifier.heightIn(min = 48.dp).testTag("onglet-sante-$i")) { Text(t) }
                }
            }
            when (onglet) {
                0 -> FileDeLInfirmerie(modele) { fiche = it }
                1 -> RegistreDesPai(modele)
                else -> PassagesDuJour(modele)
            }
        }
    }
}

@Composable
private fun FileDeLInfirmerie(modele: AppModele, ouvrirFamille: (MouvementInfirmerie) -> Unit) {
    val client = modele.client!!
    var version by remember { mutableIntStateOf(0) }
    var message by remember { mutableStateOf<String?>(null) }
    Chargeur(version, modele::sessionPerdue, { directSante(client.fileInfirmerie()) }) { f, recharger ->
        if (!f.infirmerie.ouverte) {
            Text(Sante.libelleCause(f.infirmerie.cause), style = MaterialTheme.typography.titleMedium, color = MaterialTheme.colorScheme.error)
        }
        message?.let { Text(it, color = MaterialTheme.colorScheme.error) }
        Titre("En route (${f.enRoute.size})")
        if (f.enRoute.isEmpty()) Text("Personne n'est en route.")
        f.enRoute.forEach { m -> LigneEnRoute(modele, m) { message = it; recharger() } }
        Titre("À l'infirmerie (${f.presents.size})")
        if (f.presents.isEmpty()) Text("Personne à l'infirmerie.")
        f.presents.forEach { m -> LignePresent(modele, m, ouvrirFamille) { message = it; recharger() } }
        if (f.aValider.isNotEmpty()) {
            Titre("Premiers secours à valider (${f.aValider.size})")
            f.aValider.forEach { Ligne(it.eleveNom, it.classe, heureHm(it.arriveeLe)) }
            Text("La validation se fait sur le web.", style = MaterialTheme.typography.bodySmall)
        }
    }
}

private fun libelleErreur(e: Exception): String = e.message ?: "L'opération n'a pas abouti. Réessayez."

@Composable
private fun LigneEnRoute(modele: AppModele, m: MouvementInfirmerie, termine: (String?) -> Unit) {
    var envoi by remember(m.id) { mutableStateOf(false) }
    var confidentiel by remember(m.id) { mutableStateOf(false) }
    val portee = rememberCoroutineScope()
    Ligne(m.eleveNom + if (m.urgent) " · urgent" else "", m.classe, heureHm(m.envoyeLe).ifBlank { null })
    Row(verticalAlignment = Alignment.CenterVertically) {
        Checkbox(confidentiel, { confidentiel = it }, modifier = Modifier.testTag("confidentiel-${m.id}"))
        Text("Arrivée confidentielle (aucun lieu publié, hors vue de la vie scolaire)")
    }
    Button(
        enabled = !envoi,
        modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("arrive-${m.id}"),
        onClick = {
            envoi = true
            portee.launch {
                val corps = ArriveeBody(m.eleveId, confidentiel)
                var retour: String? = null
                try {
                    modele.cles.executer(Sante.intentionArrivee(corps)) { k -> modele.client!!.enregistrerArrivee(corps, k) }
                } catch (e: ErreurApi.NonAuthentifie) {
                    modele.sessionPerdue()
                } catch (e: ErreurApi.AppliTropAncienne) {
                    MiseAJour.exiger(e.message)
                } catch (e: kotlinx.coroutines.CancellationException) {
                    throw e
                } catch (e: Exception) {
                    retour = libelleErreur(e)
                }
                envoi = false
                termine(retour)
            }
        },
    ) { Text("Est arrivé(e)") }
    HorizontalDivider()
}

@Composable
private fun LignePresent(modele: AppModele, m: MouvementInfirmerie, ouvrirFamille: (MouvementInfirmerie) -> Unit, termine: (String?) -> Unit) {
    var dialogue by remember(m.id) { mutableStateOf(false) }
    val repos = m.reposJusqua?.let { "repos jusqu'à ${heureHm(it)}" }
    Ligne(m.eleveNom, listOfNotNull(m.classe, repos).joinToString(" · ").ifBlank { null }, heureHm(m.arriveeLe).ifBlank { null })
    OutlinedButton(
        onClick = { ouvrirFamille(m) },
        modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("famille-${m.id}"),
    ) { Text("Famille et remise") }
    OutlinedButton(
        onClick = { dialogue = true },
        modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("issue-${m.id}"),
    ) { Text("Issue") }
    HorizontalDivider()
    if (dialogue) DialogueIssue(modele, m, fermer = { dialogue = false }, termine = termine)
}

/** Issue en deux gestes : choisir, puis confirmer. Les issues graves et les secours demandent le numéro appelé. */
@Composable
private fun DialogueIssue(modele: AppModele, m: MouvementInfirmerie, fermer: () -> Unit, termine: (String?) -> Unit) {
    var choix by remember { mutableStateOf<String?>(null) }
    var numero by remember { mutableStateOf<String?>(null) }
    var envoi by remember { mutableStateOf(false) }
    val portee = rememberCoroutineScope()
    val issue = choix
    val erreur = issue?.let { Sante.erreurIssue(it, numero) }
    AlertDialog(
        properties = DIALOGUE_SECURISE,
        onDismissRequest = { if (!envoi) fermer() },
        title = { Text("Issue de ${m.eleveNom}") },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                Sante.ISSUES.forEach { i ->
                    val sel = i == issue
                    val modif = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("choix-$i")
                    if (sel) Button(onClick = {}, modifier = modif) { Text(Sante.libelleIssue(i)) }
                    else OutlinedButton(onClick = { choix = i; if (i != "secours") numero = null }, modifier = modif) { Text(Sante.libelleIssue(i)) }
                }
                if (issue == "secours") {
                    Text("Numéro appelé :")
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        Sante.NUMEROS_SECOURS.forEach { n ->
                            val modif = Modifier.heightIn(min = 48.dp).testTag("numero-$n")
                            if (n == numero) Button(onClick = {}, modifier = modif) { Text(n) }
                            else OutlinedButton(onClick = { numero = n }, modifier = modif) { Text(n) }
                        }
                    }
                }
                if (issue != null && Sante.issueGrave(issue)) {
                    Text("Cette issue est enregistrée au registre et signalée à la vie scolaire.", style = MaterialTheme.typography.bodySmall)
                }
                Text("La remise à la famille, à l'internat ou au transport se fait depuis « Famille et remise ».", style = MaterialTheme.typography.bodySmall)
            }
        },
        confirmButton = {
            TextButton(
                enabled = issue != null && erreur == null && !envoi,
                onClick = {
                    val i = issue ?: return@TextButton
                    envoi = true
                    portee.launch {
                        val corps = Sante.corpsIssue(i, numero)
                        var retour: String? = null
                        try {
                            modele.cles.executer(Sante.intentionIssue(m.id, corps)) { k -> modele.client!!.poserIssue(m.id, corps, k) }
                        } catch (e: ErreurApi.NonAuthentifie) {
                            modele.sessionPerdue()
                        } catch (e: ErreurApi.AppliTropAncienne) {
                            MiseAJour.exiger(e.message)
                        } catch (e: kotlinx.coroutines.CancellationException) {
                            throw e
                        } catch (e: Exception) {
                            retour = libelleErreur(e)
                        }
                        envoi = false
                        fermer()
                        termine(retour)
                    }
                },
            ) { Text("Confirmer") }
        },
        dismissButton = { TextButton(enabled = !envoi, onClick = fermer) { Text("Annuler") } },
    )
}

@Composable
private fun RegistreDesPai(modele: AppModele) {
    val client = modele.client!!
    Chargeur("registre-pai", modele::sessionPerdue, {
        directSante(try { client.registrePai() } catch (e: ErreurApi.Interdit) { emptyList() })
    }) { lignes, _ ->
        if (lignes.isEmpty()) Text("Aucun PAI à afficher.")
        lignes.sortedByDescending { Sante.aTraiter(it) }.forEach { l ->
            val etat = buildList {
                add(Sante.libelleEtatPai(l.etat))
                if (l.versionASigner != null) add("version ${l.versionASigner} à signer")
                if (l.aRegulariser) add("à régulariser")
                if (l.soinsSuspendus) add("soins suspendus")
                if (l.ordonnanceRequise) add("ordonnance requise")
            }.joinToString(" · ")
            Ligne("${l.nom} ${l.prenom}", listOfNotNull(l.classe, etat).joinToString(" · "), l.echeance?.let { "échéance ${dateFr(it)}" })
            HorizontalDivider()
        }
        Text("La rédaction et les signatures se font sur le web.", style = MaterialTheme.typography.bodySmall)
    }
}

// ---------- Élève et famille : le PAI ----------

@Composable
fun EcranMonPai(modele: AppModele, c: EtatConnexion.Connecte) {
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Projet d'accueil individualisé")
        CarteInfirmerie(modele)
        when (c.espace.profil) {
            Profil.ELEVE -> c.me.eleveId?.let { PaiDe(modele, it) } ?: Text("Compte élève non lié.")
            Profil.FAMILLE -> AvecEnfants(modele) { e -> PaiDe(modele, e.id) }
            else -> Text(INDISPONIBLE_SANTE)
        }
    }
}

@Composable
private fun PaiDe(modele: AppModele, eleveId: String) {
    val client = modele.client!!
    Chargeur(eleveId, modele::sessionPerdue, {
        directSante(try { client.paiDeLEleve(eleveId) } catch (e: ErreurApi.Interdit) { null } catch (e: ErreurApi.Introuvable) { null })
    }) { pai: PaiDeLEleve?, recharger ->
        if (pai == null) {
            Text("Aucun PAI à afficher.")
        } else {
            Ligne(Sante.libelleEtatPai(pai.etat), listOfNotNull(pai.du?.let { "depuis le ${dateFr(it)}" }, pai.echeance?.let { "à renouveler avant le ${dateFr(it)}" }).joinToString(" · ").ifBlank { null })
            if (pai.soinsSuspendus) Text("Les soins sont suspendus : voyez l'infirmerie.", color = MaterialTheme.colorScheme.error)
            Sante.versionAffichee(pai)?.let { v ->
                HorizontalDivider()
                Ligne("Version ${v.version}", Sante.libelleStatutVersion(v.statut))
                v.signatures.forEach { s -> Ligne(Sante.libellePartie(s.partie), if (s.moi) "signé par vous" else "signé", dateFr(s.signeLe)) }
                val manque = Sante.manquantes(v)
                if (manque.isNotEmpty()) Text("Signatures attendues : ${manque.joinToString(", ")}.", modifier = Modifier.padding(top = 4.dp))
                SignerPai(modele, pai, v, recharger)
            }
            Text("Le contenu détaillé se consulte sur le web.", style = MaterialTheme.typography.bodySmall)
        }
    }
}
