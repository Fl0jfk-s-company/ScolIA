package fr.scolia.mobile.app.ecrans

import android.graphics.Bitmap
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import fr.scolia.mobile.core.CoffreDocuments
import fr.scolia.mobile.core.facturePdf
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.ChoixAccordCredit
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.FacturesFamille
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.MODULE_FACTURES
import fr.scolia.mobile.core.choisirAccordCredit
import fr.scolia.mobile.core.financesFamille
import fr.scolia.mobile.core.mesAccordsCredit
import kotlinx.coroutines.launch

/** Mes factures (socle 24) : solde, factures, prochaines échéances, mandats, accord sur les avances. Rien en cache hors ligne. */
@Composable
fun EcranFactures(modele: AppModele) {
    val client = modele.client!!
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Mes factures")
        AccordAvances(modele)
        Chargeur("factures-famille", modele::sessionPerdue, {
            Lecture(client.financesFamille(), false, System.currentTimeMillis())
        }) { espace, _ ->
            if (espace.comptes.isEmpty()) Text("Aucun compte de facturation à votre nom.", Modifier.testTag("factures-vide"))
            espace.comptes.forEach { c ->
                Titre(c.foyer)
                Text(FacturesFamille.solde(c), Modifier.testTag("factures-solde"))
                espace.releves.firstOrNull { it.foyerId == c.foyerId }?.lignes()?.forEach {
                    Text(it, Modifier.testTag("factures-comment-payer"))
                }
                c.soldesComptabilite.forEach { s -> Text(FacturesFamille.soldeComptabilite(s), Modifier.testTag("factures-solde-comptabilite")) }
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
                    PdfFacture(modele, f.id)
                    HorizontalDivider()
                }
                c.mandats.forEach { m ->
                    Text("Mandat ${m.rum} · ${m.ibanMasque} · ${m.titulaire}", style = MaterialTheme.typography.bodySmall)
                }
            }
        }
        Text(FacturesFamille.MENTION_WEB, color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}

/** La facture en PDF, affichée dans l'appli (rendu en mémoire, aucune copie durable) sur un geste explicite. */
@Composable
private fun PdfFacture(modele: AppModele, id: String) {
    val client = modele.client!!
    val contexte = LocalContext.current
    val largeur = contexte.resources.displayMetrics.widthPixels
    var demande by remember(id) { mutableStateOf(false) }
    var pages by remember(id) { mutableStateOf<List<Bitmap>?>(null) }
    var erreur by remember(id) { mutableStateOf<String?>(null) }
    OutlinedButton(onClick = { demande = !demande }, modifier = Modifier.heightIn(min = 48.dp).testTag("facture-pdf-$id")) {
        Text(if (demande) "Fermer le PDF" else "Voir en PDF")
    }
    if (!demande) return
    LaunchedEffect(id) {
        erreur = null
        try {
            val octets = client.facturePdf(id)
            if (!CoffreDocuments.estPdf(octets)) erreur = "Cette facture ne peut pas être affichée."
            else pages = withContext(Dispatchers.IO) { rendre(contexte, octets, largeur) }
        } catch (e: ErreurApi.NonAuthentifie) {
            modele.sessionPerdue()
        } catch (e: ErreurApi.AppliTropAncienne) {
            MiseAJour.exiger(e.message)
        } catch (e: kotlinx.coroutines.CancellationException) {
            throw e
        } catch (e: Exception) {
            erreur = e.message ?: "Cette facture ne peut pas être affichée."
        }
    }
    MessageErreur(erreur)
    val p = pages
    if (p == null && erreur == null) Text("Ouverture de la facture…")
    p?.forEachIndexed { i, page ->
        Image(
            page.asImageBitmap(), contentDescription = "Page ${i + 1} sur ${p.size}", contentScale = ContentScale.FillWidth,
            modifier = Modifier.fillMaxWidth(),
        )
    }
}

/** « Mes avances » : affiché seulement si l'établissement demande l'accord du foyer. */
@Composable
private fun AccordAvances(modele: AppModele) {
    val client = modele.client!!
    val portee = rememberCoroutineScope()
    var envoi by remember { mutableStateOf(false) }
    var erreur by remember { mutableStateOf<String?>(null) }
    Chargeur("accords-credit", modele::sessionPerdue, {
        Lecture(client.mesAccordsCredit(), false, System.currentTimeMillis())
    }) { accords, recharger ->
        val demandes = accords.filter { it.demande }
        if (demandes.isNotEmpty()) {
            Titre("Mes avances")
            Text(FacturesFamille.MENTION_AVANCES)
            MessageErreur(erreur)
            demandes.forEach { a ->
                Text(FacturesFamille.etatAccord(a), Modifier.testTag("accord-etat"))
                OutlinedButton(
                    enabled = !envoi, modifier = Modifier.heightIn(min = 48.dp).testTag("accord-${a.foyerId}"),
                    onClick = {
                        envoi = true
                        portee.launch {
                            erreur = null
                            try {
                                val c = ChoixAccordCredit(a.foyerId, !a.donne)
                                modele.cles.executer("accord-credit:${a.foyerId}:${c.donne}") { k -> client.choisirAccordCredit(c, k) }
                                recharger()
                            } catch (e: ErreurApi.NonAuthentifie) {
                                modele.sessionPerdue()
                            } catch (e: ErreurApi.AppliTropAncienne) {
                                MiseAJour.exiger(e.message)
                            } catch (e: kotlinx.coroutines.CancellationException) {
                                throw e
                            } catch (e: Exception) {
                                erreur = e.message
                            } finally {
                                envoi = false
                            }
                        }
                    },
                ) { Text(if (a.donne) "Retirer mon accord" else "Donner mon accord") }
            }
        }
    }
}

/** Écran du module (registre). */
val ecranFactures = EcranDeclare(MODULE_FACTURES) { m, _, _ -> EcranFactures(m) }
