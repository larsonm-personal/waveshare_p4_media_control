import { checkRetention } from "./retention.mjs";
import assert from "node:assert/strict";
import { Capacity } from "./capacity.mjs";

const capacity = new Capacity();
function sample(internalFree = 90000, psramLargest = 12000000) {
    return capacity.observe({ internalFree, internalLargest: 40000, psramFree: 14500000, psramLargest });
}
for (let i = 0; i < 4; ++i) assert.equal(sample(300000), "warmup");
for (let i = 0; i < 6; ++i) assert.equal(sample(i === 0 ? 50000 : 90000), "baseline");
assert.equal(capacity.baseline.internalFree, 90000);
// One bad window followed by a recovery must not poison the next comparison.
for (const n of [74000, 90000, 74000, 90000]) {
    for (let i = 0; i < 6; ++i) assert.equal(sample(n), "steady");
}
for (let i = 0; i < 11; ++i) sample(90000, 11000000);
assert.throws(() => sample(90000, 11000000), /psramLargest sustained loss/);
assert.throws(() => sample(0), /internalFree/);

// Recorded on the two recovery images in docs/endurance.md. Keep only
// detector inputs. Largest blocks were constant within each run.
const leakingLeases = [
    [208939, 31620216, 360],
    [208675, 31619668, 363],
    [208499, 31616940, 365],
    [208319, 31616796, 367],
    [208143, 31616704, 369],
    [207967, 31616616, 371],
].map(([internalFree, psramFree, internalBlocks]) => ({
    internalFree,
    psramFree,
    internalBlocks,
    internalLargest: 159744,
    psramLargest: 31457280,
}));
const fixedLeases = [
    [208939, 31620216, 360],
    [208675, 31619668, 363],
    [208675, 31617324, 363],
    [208675, 31617292, 363],
    [208675, 31617324, 363],
    [208675, 31617316, 363],
].map(([internalFree, psramFree, internalBlocks]) => ({
    internalFree,
    psramFree,
    internalBlocks,
    internalLargest: 159744,
    psramLargest: 31457280,
}));

// Skip idle and login. A one-off allocation or recovery is acceptable.
const reads = fixedLeases.slice(2);
checkRetention(reads);
assert.throws(() => checkRetention(leakingLeases.slice(2)), /grew on every lease/);
const cached = {
    ...reads[0],
    internalFree: reads[0].internalFree - 4096,
    internalBlocks: reads[0].internalBlocks + 3,
};
checkRetention([reads[0], cached, cached, cached]);
checkRetention([reads[0], cached, reads[0], cached]);
assert.throws(() => checkRetention(reads.slice(1)));
const leakingRepeat = [
    [207407, 31507472],
    [207231, 31500768],
    [207055, 31498824],
    [206863, 31495708],
    [206687, 31493312],
    [206503, 31491328],
    [206339, 31487272],
    [206163, 31485632],
    [205987, 31483408],
    [205811, 31482128],
    [205635, 31482160],
    [205459, 31481944],
    [205283, 31481612],
    [205107, 31481660],
    [204931, 31481572],
    [204755, 31481444],
    [204579, 31481276],
    [204403, 31481492],
    [204227, 31481300],
    [204051, 31481180],
    [203875, 31480880],
    [203699, 31480924],
    [203523, 31480764],
    [203347, 31480720],
    [203171, 31480920],
    [202995, 31480568],
    [202819, 31480420],
    [202643, 31480280],
    [202467, 31480620],
    [202291, 31480284],
    [202115, 31480020],
    [201939, 31479984],
    [201763, 31479780],
    [201587, 31479716],
].map(([internalFree, psramFree]) => ({
    internalFree,
    psramFree,
    internalLargest: 159744,
    psramLargest: 30932992,
}));
export const fixedRepeat = [
    [207759, 31508008],
    [207759, 31501468],
    [207759, 31499500],
    [207759, 31496348],
    [207759, 31494088],
    [207759, 31492080],
    [207759, 31488160],
    [207759, 31486496],
    [207759, 31484364],
    [207759, 31483496],
    [207759, 31483452],
    [207759, 31483480],
    [207759, 31483308],
    [207759, 31483400],
    [207759, 31483316],
    [207759, 31483232],
    [207759, 31483252],
    [207759, 31483336],
    [207759, 31483448],
    [207759, 31483516],
    [207759, 31483192],
    [207759, 31483428],
    [207759, 31483496],
    [207759, 31483320],
    [207759, 31483304],
    [207759, 31483492],
    [207759, 31483192],
    [207759, 31483384],
    [207759, 31483292],
    [207759, 31483480],
    [207759, 31483332],
    [207759, 31483544],
    [207759, 31483468],
    [207759, 31483480],
].map(([internalFree, psramFree]) => ({
    internalFree,
    psramFree,
    internalLargest: 159744,
    psramLargest: 30932992,
}));

function repeat(samples) {
    const detector = new Capacity();
    for (const entry of samples) detector.observe(entry);
}
repeat(fixedRepeat);
repeat(leakingRepeat.slice(0, 33));
assert.throws(() => repeat(leakingRepeat), /internalFree fell in four consecutive windows/);
