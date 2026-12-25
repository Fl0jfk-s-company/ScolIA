package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

/** Porte-monnaie de cantine (socle 25, P9) : décodage, module élèves et familles, jamais de blocage pour un solde négatif. */
class PorteMonnaieTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })
    private fun me(role: String, eleveId: String? = null) = Me("u", "x@y.fr", "e", role, eleveId, 1, "complete", "passkey", "mobile", false)

    private val reponse = """[
      {"eleve_id":"e2","eleve_libelle":"Zoé Martin","solde_centimes":2500,"etat":"ok","mouvements":[],"champ_futur":1},
      {"eleve_id":"e1","eleve_libelle":"Léo Martin","solde_centimes":-1250,"etat":"sous_plancher","mouvements":[
        {"id":"m2","numero":"M000002","nature":"debit","montant_centimes":-450,"jour":"2026-09-14","annule":false,"solde_apres_centimes":-1250},
        {"id":"m1","numero":"M000001","nature":"recharge","montant_centimes":2000,"jour":"2026-09-01","moyen":"cheque","annule":true,"solde_apres_centimes":-800}]}]"""

    @Test
    fun module_pour_les_eleves_et_les_familles_seulement() {
        assertTrue(Capacites.espacePour(me("parent"), emptyList()).contient(MODULE_PORTE_MONNAIE))
        assertTrue(Capacites.espacePour(me("eleve", "el1"), emptyList()).contient(MODULE_PORTE_MONNAIE))
        assertFalse(Capacites.espacePour(me("prof"), emptyList()).contient(MODULE_PORTE_MONNAIE))
    }

    @Test
    fun decode_ordonne_et_ne_bloque_jamais() = runTest {
        val s = FauxServeur(mapOf("GET /paiements/mon-porte-monnaie" to ReponseHttp(200, reponse)))
        val l = client(s).monPorteMonnaie()
        assertEquals(2, l.size)
        val o = PorteMonnaie.ordonnes(l)
        assertEquals("Léo Martin", o.first().eleveLibelle, "l'enfant en alerte d'abord")
        assertTrue(PorteMonnaie.enAlerte(o.first()))
        assertTrue(PorteMonnaie.libelleEtat("sous_plancher").contains("le repas reste servi"))
        assertTrue(l.first { it.eleveId == "e2" }.mouvements.isEmpty(), "un élève ne voit que son solde")
        assertEquals("Recharge (chèque) (annulée)", PorteMonnaie.libelleMouvement(o.first().mouvements[1]))
        assertEquals("14/09/2026 · Repas · -4,50 € · solde -12,50 €", PorteMonnaie.ligne(o.first().mouvements[0]).replace(' ', ' ').replace(' ', ' '))
    }
}
